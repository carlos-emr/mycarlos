//! The desktop notice for a newly filed delivery (`notify_local_arrival`): shown once, only for a
//! readable record that this link filed in this session, and never with what the document says or
//! who sent it. FAKE data only.

use super::*;
use crate::document_notification_runtime::{active::Backend, Error, Permission, Runtime};
use std::sync::{Arc, Mutex};

/// A backend that can always show a notice, and keeps every body it was given.
struct Shown(Arc<Mutex<Vec<String>>>);

impl Backend for Shown {
    fn permission(&self) -> Permission {
        Permission::Allowed
    }
    fn accept(&self, body: &str, current: &dyn Fn() -> bool) -> Result<(), Error> {
        if !current() {
            return Err(Error::Cancelled);
        }
        self.0.lock().unwrap().push(body.to_owned());
        Ok(())
    }
}

#[test]
fn should_show_the_arrival_notice_once_and_only_for_a_readable_delivery_of_this_link_and_session() {
    let (temp, store, _, _) = setup(false);
    let shown = Arc::new(Mutex::new(Vec::new()));
    let runtime = Runtime::load_for_test(
        temp.path().join("notices.json"),
        Box::new(Shown(Arc::clone(&shown))),
    );
    assert!(store.notifications.set(Arc::new(runtime)).is_ok());
    store.set_notifications(true).ok().unwrap();
    let (link, outer, opened, checked) = signed_delivery();
    let patient = opened.manifest.patient.name.clone();
    let clinic = link.clinic.as_ref().unwrap().clinic_name.clone();
    add_link(&store, &link);
    let session = store.portal_link_ticket();
    let (record, added) = store
        .commit_delivery(&outer, opened, &link, &checked, 200, session)
        .unwrap();
    assert!(added);
    // Not for another link (one the vault does not hold), a record that is not there, or an
    // earlier session.
    let mut other = link.clone();
    other.id = Uuid::new_v4();
    store.notify_local_arrival(record, &other, session);
    store.notify_local_arrival(Uuid::new_v4(), &link, session);
    store.notify_local_arrival(record, &link, session.wrapping_add(1));
    assert!(shown.lock().unwrap().is_empty());
    // Once for the filed record, and not again for the same delivery.
    store.notify_local_arrival(record, &link, session);
    store.notify_local_arrival(record, &link, session);
    let bodies = shown.lock().unwrap().clone();
    assert_eq!(bodies.len(), 1, "{bodies:?}");
    // The notice is generic: no patient name, clinic name or document title on the screen.
    assert!(!bodies[0].contains(&patient), "{bodies:?}");
    assert!(!bodies[0].contains(&clinic), "{bodies:?}");
}

#[test]
fn should_show_no_arrival_notice_for_a_hidden_delivery_or_with_the_notices_off() {
    for hidden in [true, false] {
        let (temp, store, _, _) = setup(false);
        let shown = Arc::new(Mutex::new(Vec::new()));
        let runtime = Runtime::load_for_test(
            temp.path().join("notices.json"),
            Box::new(Shown(Arc::clone(&shown))),
        );
        assert!(store.notifications.set(Arc::new(runtime)).is_ok());
        store.set_notifications(true).ok().unwrap();
        let (link, outer, opened, checked) = signed_delivery();
        add_link(&store, &link);
        let session = store.portal_link_ticket();
        let (record, added) = store
            .commit_delivery(&outer, opened, &link, &checked, 200, session)
            .unwrap();
        assert!(added);
        if hidden {
            store.hide_record(record, 300).unwrap();
        } else {
            store.set_notifications(false).ok().unwrap();
        }
        store.notify_local_arrival(record, &link, session);
        assert!(shown.lock().unwrap().is_empty(), "hidden: {hidden}");
    }
}
