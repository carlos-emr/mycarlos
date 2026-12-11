//! The "New" marker on a vault (`new_marker.rs`): which documents are new, what clears them, and
//! what a lock, a restore and a missing file do. FAKE data only. The vault's own manifest is
//! never written by it: only the small sealed file beside `vault-home`.
use super::*;
use crate::new_marker::{self, Context, SeenState};

const PASSWORD: &str = "meadow-planet-copper-window-743";

/// A vault with one document a linked clinic delivered, filed at `at` milliseconds, and the seen
/// state starting at `seen_up_to`.
fn vault(at: u64, seen_up_to: u64) -> (tempfile::TempDir, VaultStore, Uuid) {
    let (temp, store, _link, id) = delivery::pair_original_fixture_for_test();
    // The fixture's delivery waits in Shared with me: file it under the person, as a delivery
    // for them is.
    store
        .mutate_recorded(|manifest, _| {
            let shared = shared_profile_id(manifest.vault_id);
            let person = manifest
                .profiles
                .iter()
                .find(|profile| profile.id != shared)
                .unwrap()
                .id;
            manifest
                .records
                .iter_mut()
                .find(|record| record.id == id)
                .unwrap()
                .profile_id = person;
            Ok(())
        })
        .unwrap();
    set_filed(&store, id, at);
    set_state(&store, SeenState::starting_at(seen_up_to));
    (temp, store, id)
}

fn set_filed(store: &VaultStore, id: Uuid, at: u64) {
    store
        .mutate_recorded(|manifest, _| {
            manifest
                .records
                .iter_mut()
                .find(|record| record.id == id)
                .unwrap()
                .imported_at_ms = at;
            Ok(())
        })
        .unwrap();
}

fn set_state(store: &VaultStore, state: SeenState) {
    let guard = store.session();
    let unlocked = guard.as_ref().unwrap();
    let context = store.new_marker_context(unlocked);
    let path = marker_order::path_beside(context.vault_home.unwrap(), context.vault_id).unwrap();
    let key = new_marker::derive_key(context.vault_id, context.master_key);
    let fence = marker_history_fence(&unlocked.manifest).unwrap();
    marker_order::save(&path, &key, &marker_order::State::migrate(fence, state)).unwrap();
    unlocked.new_marker.forget_for_test();
}

fn filed_delivery(store: &VaultStore, at: u64) -> Uuid {
    let (link, person) = {
        let guard = store.session();
        let vault = guard.as_ref().unwrap();
        let shared = shared_profile_id(vault.manifest.vault_id);
        let link_id = vault
            .manifest
            .records
            .iter()
            .find_map(|record| record.delivery.as_ref())
            .unwrap()
            .link_id;
        (
            vault
                .manifest
                .portal_links
                .iter()
                .find(|link| link.id == link_id)
                .unwrap()
                .clone(),
            vault
                .manifest
                .profiles
                .iter()
                .find(|person| person.id != shared)
                .unwrap()
                .id,
        )
    };
    let id = delivery::automatic_pending_fixture_for_test(store, &link);
    store
        .mutate_recorded(|manifest, _| {
            let record = manifest
                .records
                .iter_mut()
                .find(|record| record.id == id)
                .unwrap();
            record.imported_at_ms = at;
            record.profile_id = person;
            Ok(())
        })
        .unwrap();
    id
}

fn marker_state(store: &VaultStore) -> marker_order::State {
    let guard = store.session();
    let vault = guard.as_ref().unwrap();
    let id = vault.manifest.vault_id;
    let path = marker_order::path_beside(vault_home(&store.root).unwrap(), id).unwrap();
    marker_order::load_for_test(&path, &new_marker::derive_key(id, &vault.master_key))
}

fn is_new(store: &VaultStore, id: Uuid) -> bool {
    store
        .snapshot()
        .unwrap()
        .records
        .iter()
        .find(|record| record.id == id)
        .unwrap()
        .is_new
}

fn seen_file(store: &VaultStore) -> std::path::PathBuf {
    let vault_id = store.session().as_ref().unwrap().manifest.vault_id;
    marker_order::path_beside(vault_home(&store.root).unwrap(), vault_id).unwrap()
}

fn restore_cutoff(
    store: &VaultStore,
    path: &Path,
) -> (new_marker::RestorePhase, marker_order::Fence) {
    let session = store.session();
    let vault = session.as_ref().unwrap();
    let (phase, cutoff) = new_marker::restore_directory_cutoff(
        path.file_name().unwrap().to_str().unwrap(),
        &store.root,
        vault.manifest.vault_id,
        &vault.master_key,
    )
    .unwrap();
    let Some(new_marker::RestoreBoundary::History(fence)) = cutoff else {
        panic!("the verified restore omitted its history fence");
    };
    (phase, fence)
}

#[test]
fn a_clinic_document_filed_after_seen_up_to_is_new_and_one_filed_before_is_not() {
    let (_temp, store, id) = vault(5_000, 1_000);
    assert!(is_new(&store, id));
    set_filed(&store, id, 1_000);
    assert!(!is_new(&store, id));
    set_filed(&store, id, 999);
    assert!(!is_new(&store, id));
}

#[test]
fn opening_a_document_clears_that_one_and_only_that_one_and_nothing_else_does() {
    let (_temp, store, id) = vault(5_000, 1_000);
    // Looking at the list, unlocking again and time passing do not clear it.
    for _ in 0..3 {
        assert!(is_new(&store, id));
    }
    store.lock();
    store.unlock(PASSWORD).unwrap();
    assert!(is_new(&store, id));
    // An id that is not a new clinic document is ignored and changes nothing.
    store.mark_seen(&[Uuid::new_v4()]).unwrap();
    assert!(is_new(&store, id));
    store.mark_seen(&[id]).unwrap();
    assert!(!is_new(&store, id));
    // It stays seen after a lock and an unlock: the state is in the file.
    store.lock();
    store.unlock(PASSWORD).unwrap();
    assert!(!is_new(&store, id));
}

#[test]
fn only_a_truly_full_opened_list_triggers_clear_all() {
    for has_obsolete in [false, true] {
        let (_temp, store, target) = vault(5_000, 1_000);
        let opened: Vec<_> = (1..=new_marker::MAX_OPENED as u128)
            .map(Uuid::from_u128)
            .collect();
        let hidden = opened[0];
        let obsolete = *opened.last().unwrap();
        let unopened = Uuid::from_u128(10_001);
        let already_seen = Uuid::from_u128(10_002);
        let hidden_filed = u64::MAX - 1;
        {
            // Capacity concerns only record metadata. Reuse one synthetic delivery's shape
            // in memory without manufacturing a thousand encrypted PDF objects.
            let mut guard = store.session();
            let unlocked = guard.as_mut().unwrap();
            let template = unlocked
                .manifest
                .records
                .iter()
                .find(|record| record.id == target)
                .unwrap()
                .clone();
            for id in opened.iter().copied().chain([unopened, already_seen]) {
                if has_obsolete && id == obsolete {
                    continue;
                }
                let mut record = template.clone();
                record.id = id;
                if id == hidden {
                    record.imported_at_ms = hidden_filed;
                    record.hidden = Some(Hidden {
                        at_ms: 6_000,
                        reason: HiddenReason::Patient,
                    });
                } else if id == already_seen {
                    record.imported_at_ms = 1_000;
                }
                unlocked.manifest.records.push(record);
            }
        }
        let mut state = SeenState::starting_at(1_000);
        state.mark_opened(&opened, &[], 6_000);
        set_state(&store, state);

        // A visible document already below the boundary does not spend an opened slot.
        if !has_obsolete {
            store.mark_seen(&[already_seen]).unwrap();
            assert!(is_new(&store, unopened));
        }
        assert!(is_new(&store, target));
        store.mark_seen(&[target]).unwrap();
        assert!(!is_new(&store, target));
        assert_eq!(is_new(&store, unopened), has_obsolete);
        if has_obsolete {
            assert!(marker_state(&store).opened().contains(&hidden));
        } else {
            assert!(marker_state(&store).opened().is_empty());
        }
    }
}

#[test]
fn mark_all_as_seen_clears_everything_filed_so_far_and_a_later_arrival_is_new() {
    let (_temp, store, id) = vault(5_000, 1_000);
    store.mark_all_seen().unwrap();
    assert!(!is_new(&store, id));
    // The same vault later receives another document: filed after what was marked.
    let later = filed_delivery(&store, 9_000);
    assert!(is_new(&store, later));
    store.mark_all_seen().unwrap();
    assert!(!is_new(&store, later));
}

#[test]
fn fresh_bootstrap_keeps_existing_future_records_seen_and_equal_or_backdated_arrivals_new() {
    let (_temp, store, present) = vault(5_000, 1_000);
    let path = seen_file(&store);
    store.lock();
    remove_owned_file(path, Removable::SeenMarker).unwrap();
    store.unlock(PASSWORD).unwrap();
    set_filed(&store, present, u64::MAX - 1);
    assert!(!is_new(&store, present));
    let equal = filed_delivery(&store, u64::MAX - 1);
    let backdated = filed_delivery(&store, 1);
    assert!(is_new(&store, equal));
    assert!(is_new(&store, backdated));
    store.mark_seen(&[equal]).unwrap();
    store.lock();
    store.unlock(PASSWORD).unwrap();
    assert!(!is_new(&store, present));
    assert!(!is_new(&store, equal));
    assert!(is_new(&store, backdated));
}

#[test]
fn v1_migration_preserves_pre_fence_unseen_and_opened_decisions() {
    let (_temp, store, opened) = vault(5_000, 1_000);
    let future_unseen = filed_delivery(&store, u64::MAX - 1);
    let legacy_path = {
        let guard = store.session();
        let vault = guard.as_ref().unwrap();
        let id = vault.manifest.vault_id;
        let path = new_marker::path_beside(vault_home(&store.root).unwrap(), id).unwrap();
        let key = new_marker::derive_key(id, &vault.master_key);
        let mut state = SeenState::starting_at(1_000);
        state.mark_opened(&[opened], &[], 10_000);
        new_marker::save(&path, &key, &state).unwrap();
        path
    };
    remove_owned_file(seen_file(&store), Removable::SeenMarker).unwrap();
    with_slot(&store, |slot| slot.forget_for_test());
    assert!(is_new(&store, future_unseen));
    assert!(!is_new(&store, opened));
    assert!(!legacy_path.exists());
    let later = filed_delivery(&store, 1_000);
    store.lock();
    store.unlock(PASSWORD).unwrap();
    assert!(is_new(&store, later));
    assert!(is_new(&store, future_unseen));
    assert!(!is_new(&store, opened));
}

#[test]
fn a_failed_first_marker_save_keeps_fresh_and_legacy_fences_across_relock() {
    for legacy in [false, true] {
        let (_temp, store, previous) = vault(5_000, 1_000);
        let future = filed_delivery(&store, u64::MAX - 1);
        let root = store.root.clone();
        let mut saved_legacy = None;
        if legacy {
            let guard = store.session();
            let vault = guard.as_ref().unwrap();
            let id = vault.manifest.vault_id;
            let path = new_marker::path_beside(vault_home(&root).unwrap(), id).unwrap();
            let key = new_marker::derive_key(id, &vault.master_key);
            let mut state = SeenState::starting_at(1_000);
            state.mark_opened(&[previous], &[], 10_000);
            new_marker::save(&path, &key, &state).unwrap();
            saved_legacy = Some((path.clone(), std::fs::read(path).unwrap()));
        }
        let marker = seen_file(&store);
        remove_owned_file(&marker, Removable::SeenMarker).unwrap();
        with_slot(&store, |slot| {
            slot.forget_for_test();
            slot.fail_initial_save_for_test();
        });
        assert!(!store.snapshot().unwrap().new_marker_available);
        assert!(marker_order::bootstrap_exists(&root));
        let equal = filed_delivery(&store, 1_000);
        let backdated = filed_delivery(&store, 1);
        assert!(!marker.exists());
        if let Some((path, bytes)) = &saved_legacy {
            assert_eq!(&std::fs::read(path).unwrap(), bytes);
        }
        store.lock();
        let reopened = VaultStore::new(root.clone());
        reopened.unlock(PASSWORD).unwrap();
        assert!(!is_new(&reopened, previous));
        assert_eq!(is_new(&reopened, future), legacy);
        assert!(is_new(&reopened, equal));
        assert!(is_new(&reopened, backdated));
        assert!(marker.is_file());
        assert!(!marker_order::bootstrap_exists(&root));
    }
}

#[test]
fn delivery_remains_accessible_when_neither_initial_marker_write_can_land() {
    for legacy in [false, true] {
        let (_temp, store, prior) = vault(5_000, 1_000);
        let root = store.root.clone();
        let prior_file = if legacy {
            let session = store.session();
            let vault = session.as_ref().unwrap();
            let id = vault.manifest.vault_id;
            let path = new_marker::path_beside(vault_home(&root).unwrap(), id).unwrap();
            let key = new_marker::derive_key(id, &vault.master_key);
            new_marker::save(&path, &key, &SeenState::starting_at(1_000)).unwrap();
            Some((path.clone(), std::fs::read(path).unwrap()))
        } else {
            None
        };
        let marker = seen_file(&store);
        remove_owned_file(&marker, Removable::SeenMarker).unwrap();
        with_slot(&store, |slot| {
            slot.forget_for_test();
            slot.fail_initial_save_for_test();
            slot.fail_bootstrap_save_for_test();
        });
        assert!(!store.snapshot().unwrap().new_marker_available);
        let arrival = filed_delivery(&store, 1);
        let snapshot = store.snapshot().unwrap();
        assert!(!snapshot.new_marker_available);
        assert!(snapshot
            .records
            .iter()
            .any(|record| record.id == arrival && record.available));
        assert!(!marker.exists());
        assert!(!marker_order::bootstrap_exists(&root));
        if let Some((path, bytes)) = &prior_file {
            assert_eq!(&std::fs::read(path).unwrap(), bytes);
        }

        store.lock();
        let reopened = VaultStore::new(root);
        reopened.unlock(PASSWORD).unwrap();
        let snapshot = reopened.snapshot().unwrap();
        assert!(snapshot.new_marker_available);
        assert_eq!(is_new(&reopened, prior), legacy);
        // With no durable evidence of the attempted initialization, the saved delivery stays
        // accessible, but it is indistinguishable from a pre-existing record for New.
        assert!(snapshot
            .records
            .iter()
            .any(|record| record.id == arrival && record.available && !record.is_new));
        let mut bytes = Vec::new();
        reopened.export(arrival, &mut bytes).unwrap();
        assert!(!bytes.is_empty());
    }
}

#[test]
fn a_missing_post_fence_segment_suppresses_markers_until_a_verified_retry() {
    let (_temp, store, _present) = vault(5_000, 1_000);
    let arrival = filed_delivery(&store, 1);
    let marker = seen_file(&store);
    let before = std::fs::read(&marker).unwrap();
    let object = {
        let guard = store.session();
        let vault = guard.as_ref().unwrap();
        let segment = vault
            .manifest
            .history
            .segments
            .iter()
            .rev()
            .find(|segment| segment.entry_count != 0)
            .unwrap();
        store.root.join("objects").join(&segment.object_name)
    };
    let saved = object.with_extension("FAKE-held");
    std::fs::rename(&object, &saved).unwrap();
    let unavailable = store.snapshot().unwrap();
    assert!(!unavailable.new_marker_available);
    assert!(unavailable
        .records
        .iter()
        .all(|record| !record.is_new && !record.new_marker_eligible));
    assert!(matches!(store.mark_all_seen(), Err(VaultError::Storage)));
    assert_eq!(std::fs::read(&marker).unwrap(), before);
    std::fs::rename(&saved, &object).unwrap();
    assert!(is_new(&store, arrival));
    assert_eq!(std::fs::read(marker).unwrap(), before);
}

#[test]
fn a_divergent_or_over_budget_history_tip_cannot_replace_the_marker() {
    let (_temp, store, id) = vault(5_000, 1_000);
    assert!(is_new(&store, id));
    let marker = seen_file(&store);
    let before = std::fs::read(&marker).unwrap();
    let (head, count) = {
        let guard = store.session();
        let vault = guard.as_ref().unwrap();
        (
            vault.manifest.history.head.clone(),
            vault.manifest.history.count,
        )
    };
    for (test_head, test_count) in [("0".repeat(64), count), (head.clone(), count + 32_769)] {
        {
            let mut guard = store.session();
            let history = &mut guard.as_mut().unwrap().manifest.history;
            history.head = test_head;
            history.count = test_count;
        }
        assert!(!store.snapshot().unwrap().new_marker_available);
        assert_eq!(std::fs::read(&marker).unwrap(), before);
    }
    {
        let mut guard = store.session();
        let history = &mut guard.as_mut().unwrap().manifest.history;
        history.head = head;
        history.count = count;
    }
    assert!(is_new(&store, id));
}

#[test]
fn bounded_retries_finish_healthy_history_without_exposing_partial_results() {
    let (_temp, store, existing) = vault(5_000, 1_000);
    let late = filed_delivery(&store, 1);
    store
        .mutate_recorded(|_, history| {
            history.extend((0..6).map(|at| HistoryEntry::new(HistoryEvent::Unlocked, at)));
            Ok(())
        })
        .unwrap();
    let path = seen_file(&store);
    let before = std::fs::read(&path).unwrap();
    let _small_budget = FailAtForTest::boundary(&["short-new-marker-history-scan"]);
    let partial = store.snapshot().unwrap();
    assert!(!partial.new_marker_available);
    assert!(partial
        .records
        .iter()
        .all(|record| !record.is_new && !record.new_marker_eligible));
    // An append changes the pinned tip and restarts the in-memory proof.
    let another = filed_delivery(&store, 1_000);
    let mut completed = false;
    for attempt in 0..12 {
        let snapshot = store.snapshot().unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), before);
        if snapshot.new_marker_available {
            assert!(attempt > 1);
            assert!(snapshot
                .records
                .iter()
                .any(|record| record.id == existing && record.is_new));
            assert!(snapshot
                .records
                .iter()
                .any(|record| record.id == late && record.is_new));
            assert!(snapshot
                .records
                .iter()
                .any(|record| record.id == another && record.is_new));
            completed = true;
            break;
        }
        assert!(snapshot
            .records
            .iter()
            .all(|record| !record.is_new && !record.new_marker_eligible));
    }
    assert!(completed);
    store.lock();
    store.unlock(PASSWORD).unwrap();
    assert!(!store.snapshot().unwrap().new_marker_available);
    let reopened = (0..12)
        .find_map(|_| {
            let snapshot = store.snapshot().unwrap();
            snapshot.new_marker_available.then_some(snapshot)
        })
        .unwrap();
    assert!(reopened
        .records
        .iter()
        .any(|record| record.id == another && record.is_new));
}

#[test]
fn authenticated_order_ignores_record_reordering_and_retirement() {
    let (_temp, store, present) = vault(5_000, 1_000);
    let first = filed_delivery(&store, 1);
    let second = filed_delivery(&store, 1);
    store.mark_seen(&[first]).unwrap();
    store
        .mutate_recorded(|manifest, _| {
            manifest.records.reverse();
            manifest.records.retain(|record| record.id != present);
            Ok(())
        })
        .unwrap();
    store.lock();
    store.unlock(PASSWORD).unwrap();
    assert!(!is_new(&store, first));
    assert!(is_new(&store, second));
    assert!(store
        .snapshot()
        .unwrap()
        .records
        .iter()
        .all(|record| record.id != present));
}

#[test]
fn a_large_healthy_history_only_reads_the_suffix_after_bootstrap() {
    let (_temp, store, present) = vault(5_000, 1_000);
    let append = |events| {
        store
            .mutate_recorded(|_, history| {
                history.extend((0..events).map(|at| HistoryEntry::new(HistoryEvent::Unlocked, at)));
                Ok(())
            })
            .unwrap();
    };
    append(4_096);
    let older = {
        let guard = store.session();
        let history = &guard.as_ref().unwrap().manifest.history;
        assert!(
            history
                .segments
                .iter()
                .filter(|segment| segment.entry_count > 0)
                .count()
                > 2
        );
        store
            .root
            .join("objects")
            .join(&history.segments[0].object_name)
    };
    let saved = older.with_extension("FAKE-held");
    std::fs::rename(&older, &saved).unwrap();
    remove_owned_file(seen_file(&store), Removable::SeenMarker).unwrap();
    with_slot(&store, |slot| slot.forget_for_test());
    assert!(!is_new(&store, present));
    assert!(store.snapshot().unwrap().new_marker_available);
    let start = marker_state(&store).fence();
    let delivery = filed_delivery(&store, 1);
    append(2_048);
    let started = Instant::now();
    assert!(is_new(&store, delivery));
    eprintln!(
        "verified 2,049 post-fence events in {:?}",
        started.elapsed()
    );
    assert!(marker_state(&store).fence().count > start.count);
    assert!(!is_new(&store, present));
    std::fs::rename(&saved, &older).unwrap();
}

#[test]
fn a_document_the_patient_added_themselves_is_never_new() {
    let (_temp, store, id) = vault(5_000, 1_000);
    store
        .mutate_recorded(|manifest, _| {
            manifest
                .records
                .iter_mut()
                .find(|record| record.id == id)
                .unwrap()
                .delivery = None;
            Ok(())
        })
        .unwrap();
    assert!(!is_new(&store, id));
    // Nor does it enter the opened list.
    store.mark_seen(&[id]).unwrap();
    assert!(marker_state(&store).opened().is_empty());
}

#[test]
fn a_hidden_document_is_not_new_and_is_new_again_only_when_it_is_shown() {
    let (_temp, store, id) = vault(5_000, 1_000);
    store.hide_record(id, 6_000).unwrap();
    assert!(!is_new(&store, id));
    store.unhide_record(id).unwrap();
    assert!(is_new(&store, id));
}

#[test]
fn only_a_delivered_visible_document_outside_shared_with_me_that_was_not_carried_can_be_new() {
    // Every combination of the four things the rule looks at: only one of them is a candidate.
    for bits in 0..16_u8 {
        let (delivered, carried, hidden, in_shared) =
            (bits & 1 != 0, bits & 2 != 0, bits & 4 != 0, bits & 8 != 0);
        assert_eq!(
            new_marker_rule(delivered, carried, hidden, in_shared),
            bits == 1,
            "{bits:04b}"
        );
    }
    // And on a real record: waiting in Shared with me is out, a person who is hidden has none.
    let (_temp, store, id) = vault(5_000, 1_000);
    let guard = store.session();
    let unlocked = guard.as_ref().unwrap();
    let record = unlocked
        .manifest
        .records
        .iter()
        .find(|record| record.id == id)
        .unwrap();
    assert!(is_new_candidate(
        record,
        shared_profile_id(unlocked.manifest.vault_id)
    ));
    assert!(!is_new_candidate(record, record.profile_id));
    assert!(
        new_marker_records(unlocked, &unlocked.manifest.folders_in_reach())
            .iter()
            .any(|record| record.id == id && record.visible)
    );
}

#[test]
fn a_missing_file_means_nothing_is_new_and_the_file_is_written_at_once() {
    let (_temp, store, id) = vault(5_000, 1_000);
    assert!(is_new(&store, id));
    let path = seen_file(&store);
    assert!(path.exists());
    assert_eq!(
        std::fs::metadata(&path).unwrap().len(),
        marker_order::FILE_BYTES as u64
    );
    // A restored backup, a vault moved to another folder or a deleted file starts at the
    // current history tip. This also covers records with future wall-clock timestamps.
    set_filed(&store, id, u64::MAX - 1);
    store.lock();
    std::fs::rename(&path, path.with_extension("moved")).unwrap();
    store.unlock(PASSWORD).unwrap();
    assert!(!is_new(&store, id));
    assert!(path.exists());
    assert!(store.snapshot().unwrap().new_marker_available);
}

#[test]
fn a_restored_vault_opens_and_retries_blocked_marker_cleanup_on_the_next_unlock() {
    let (_temp, store, id) = vault(5_000, 1_000);
    let mut backup = Vec::new();
    store.backup(&mut backup, 6_000).unwrap();
    let marker = seen_file(&store);
    let previous = std::fs::read(&marker).unwrap();
    store.lock();

    let failure = FailAtForTest::boundary(&["restore.before-sidecar-seed"]);
    store
        .restore(
            std::io::Cursor::new(backup),
            RestoreCredential::Passphrase(PASSWORD),
            true,
        )
        .unwrap();
    store.unlock(PASSWORD).unwrap();
    assert!(!is_new(&store, id));
    assert_eq!(std::fs::read(&marker).unwrap(), previous);
    let pending = find_restore_marker_directory(&store.root).unwrap().unwrap();
    let name = pending.file_name().unwrap().as_encoded_bytes();
    let mut new_backup = Vec::new();
    store.backup(&mut new_backup, 7_000).unwrap();
    assert!(!new_backup.windows(name.len()).any(|bytes| bytes == name));

    let (phase, _) = restore_cutoff(&store, &pending);
    assert_eq!(phase, new_marker::RestorePhase::Pending);
    let arrival = filed_delivery(&store, 1);
    for _ in 0..2 {
        store.lock();
        store.unlock(PASSWORD).unwrap();
        assert!(is_new(&store, arrival));
        assert_eq!(std::fs::read(&marker).unwrap(), previous);
        assert_eq!(
            find_restore_marker_directory(&store.root).unwrap(),
            Some(pending.clone())
        );
    }

    store.lock();
    drop(failure);
    store.unlock(PASSWORD).unwrap();
    assert!(is_new(&store, arrival));
    assert!(marker.is_file());
    assert!(find_restore_marker_directory(&store.root)
        .unwrap()
        .is_none());
}

#[test]
fn moving_a_restored_vault_without_its_sidecar_starts_clean_in_the_new_slot() {
    let (temp, store, id) = vault(5_000, 1_000);
    let mut backup = Vec::new();
    store.backup(&mut backup, 6_000).unwrap();
    let marker = seen_file(&store);
    let previous = std::fs::read(&marker).unwrap();
    store.lock();
    store
        .restore(
            std::io::Cursor::new(backup),
            RestoreCredential::Passphrase(PASSWORD),
            true,
        )
        .unwrap();
    let arrival;
    {
        let _failure = FailAtForTest::boundary(&["restore.before-sidecar-seed"]);
        store.unlock(PASSWORD).unwrap();
        let pending = find_restore_marker_directory(&store.root).unwrap().unwrap();
        restore_cutoff(&store, &pending);
        arrival = filed_delivery(&store, 1);
        assert!(is_new(&store, arrival));
        store.lock();
    }

    let new_home = temp.path().join("moved").join("vault-home");
    std::fs::create_dir_all(&new_home).unwrap();
    let moved_root = new_home.join("vault-v1");
    std::fs::rename(&store.root, &moved_root).unwrap();
    let moved = VaultStore::new(moved_root);
    moved.unlock(PASSWORD).unwrap();
    assert!(!is_new(&moved, id));
    assert!(!is_new(&moved, arrival));
    assert_ne!(seen_file(&moved), marker);
    assert_eq!(std::fs::read(&marker).unwrap(), previous);
    assert!(find_restore_marker_directory(&moved.root)
        .unwrap()
        .is_none());
}

#[test]
fn setting_aside_a_restored_vault_removes_its_pending_marker_and_sibling() {
    let (_temp, store, _id) = vault(5_000, 1_000);
    let mut backup = Vec::new();
    store.backup(&mut backup, 6_000).unwrap();
    let marker = seen_file(&store);
    let unrelated = marker.with_file_name(new_marker::file_name(Uuid::new_v4()));
    std::fs::write(&unrelated, b"FAKE other vault marker").unwrap();
    store.lock();
    store
        .restore(
            std::io::Cursor::new(backup),
            RestoreCredential::Passphrase(PASSWORD),
            true,
        )
        .unwrap();
    assert!(find_restore_marker_directory(&store.root)
        .unwrap()
        .is_some());
    store.reset().unwrap();
    let destination = store.last_set_aside.lock().unwrap().clone().unwrap();
    let retired = vault_home(&store.root).unwrap().join(destination);
    assert!(retired.is_dir());
    assert!(find_restore_marker_directory(&retired).unwrap().is_none());
    assert!(!marker.exists());
    assert_eq!(
        std::fs::read(unrelated).unwrap(),
        b"FAKE other vault marker"
    );
}

#[test]
fn a_restore_sync_failure_keeps_later_markers_in_memory_until_a_durable_open() {
    let (_temp, store, id) = vault(5_000, 1_000);
    let mut backup = Vec::new();
    store.backup(&mut backup, 6_000).unwrap();
    let marker = seen_file(&store);
    store.lock();
    store
        .restore(
            std::io::Cursor::new(backup),
            RestoreCredential::Passphrase(PASSWORD),
            true,
        )
        .unwrap();
    let pending = find_restore_marker_directory(&store.root).unwrap().unwrap();
    {
        let _failure = FailAtForTest::boundary(&["restore.before-seen-reset-sync"]);
        store.unlock(PASSWORD).unwrap();
    }
    assert!(!pending.exists());
    let applied = find_restore_marker_directory(&store.root).unwrap().unwrap();
    assert!(applied.is_dir());
    assert!(!is_new(&store, id));
    let seeded = std::fs::read(&marker).unwrap();
    let (phase, baseline) = restore_cutoff(&store, &applied);
    assert_eq!(phase, new_marker::RestorePhase::Applied);
    assert_eq!(marker_state(&store).fence(), baseline);
    // A delivery after restore and before the next unlock stays new even with a backdated clock.
    let arrival = filed_delivery(&store, 1);
    assert!(is_new(&store, arrival));
    assert!(matches!(
        store.mark_seen(&[arrival]),
        Err(VaultError::Storage)
    ));
    assert_eq!(std::fs::read(&marker).unwrap(), seeded);

    store.lock();
    // Model the pending name returning after a rename that did not reach durable storage.
    std::fs::rename(&applied, &pending).unwrap();
    store.unlock(PASSWORD).unwrap();
    assert!(is_new(&store, arrival));
    assert!(!pending.exists());
    assert!(!applied.exists());
    store.mark_seen(&[arrival]).unwrap();
    store.lock();
    store.unlock(PASSWORD).unwrap();
    assert!(!is_new(&store, arrival));
}

#[test]
fn a_failed_restore_staging_mkdir_preserves_the_original_vault_and_marker() {
    let (_temp, store, id) = vault(5_000, 1_000);
    let mut backup = Vec::new();
    store.backup(&mut backup, 6_000).unwrap();
    // The live vault is ahead of its backup, even though they share a vault ID.
    set_filed(&store, id, 7_000);
    let before = store.snapshot().unwrap();
    let marker = seen_file(&store);
    let previous = std::fs::read(&marker).unwrap();
    store.lock();
    {
        let _failure = FailAtForTest::boundary(&["restore.before-seen-boundary"]);
        assert!(matches!(
            store.restore(
                std::io::Cursor::new(backup),
                RestoreCredential::Passphrase(PASSWORD),
                true,
            ),
            Err(VaultError::NoSpace)
        ));
    }
    assert!(!restore_ready_path(&store.root).unwrap().exists());
    assert!(find_restore_marker_directory(&store.root)
        .unwrap()
        .is_none());
    store.unlock(PASSWORD).unwrap();
    assert_eq!(store.snapshot().unwrap().records, before.records);
    assert!(is_new(&store, id));
    assert_eq!(std::fs::read(&marker).unwrap(), previous);
}

#[test]
fn a_damaged_restore_boundary_does_not_reuse_or_overwrite_the_previous_marker() {
    let (_temp, store, id) = vault(5_000, 1_000);
    let mut backup = Vec::new();
    store.backup(&mut backup, 6_000).unwrap();
    let marker = seen_file(&store);
    let previous = std::fs::read(&marker).unwrap();
    store.lock();
    store
        .restore(
            std::io::Cursor::new(backup),
            RestoreCredential::Passphrase(PASSWORD),
            true,
        )
        .unwrap();
    let pending = find_restore_marker_directory(&store.root).unwrap().unwrap();
    // Swapping in an applied prefix cannot authenticate that the previous sidecar was seeded.
    let name = pending.file_name().unwrap().to_str().unwrap();
    let hex = name
        .strip_prefix(new_marker::RESTORE_ORDER_DIR_PREFIX)
        .unwrap();
    let damaged = store
        .root
        .join(format!("{}{hex}", new_marker::APPLIED_ORDER_DIR_PREFIX));
    std::fs::rename(&pending, &damaged).unwrap();

    store.unlock(PASSWORD).unwrap();
    assert!(!is_new(&store, id));
    assert!(store
        .snapshot()
        .unwrap()
        .records
        .iter()
        .all(|record| !record.new_marker_eligible));
    assert_eq!(std::fs::read(&marker).unwrap(), previous);
    assert!(damaged.is_dir());
}

#[test]
fn restore_rollback_preserves_the_original_marker_until_a_replacement_activates() {
    const CASES: &[(&[&str], bool)] = &[
        (&["restore.before-retire"], false),
        (&["restore.before-activate"], false),
        (
            &["restore.before-activate", "restore.before-rollback"],
            true,
        ),
    ];
    for &(boundaries, resumes) in CASES {
        let (_temp, store, id) = vault(5_000, 1_000);
        let mut backup = Vec::new();
        store.backup(&mut backup, 6_000).unwrap();
        let marker = seen_file(&store);
        let before = std::fs::read(&marker).unwrap();
        store.lock();
        let result = {
            let _failure = FailAtForTest::boundary(boundaries);
            store.restore(
                std::io::Cursor::new(backup),
                RestoreCredential::Passphrase(PASSWORD),
                true,
            )
        };
        assert_eq!(std::fs::read(&marker).unwrap(), before);
        if resumes {
            assert!(matches!(result, Err(VaultError::RestoreUnfinished)));
        } else {
            assert!(matches!(result, Err(VaultError::NoSpace)));
            assert!(find_restore_marker_directory(&store.root)
                .unwrap()
                .is_none());
        }
        // Activation on startup does not let unauthenticated code delete the sidecar.
        assert!(matches!(
            store.unlock("FAKE wrong passphrase"),
            Err(VaultError::WrongPassphrase)
        ));
        assert_eq!(std::fs::read(&marker).unwrap(), before);
        store.unlock(PASSWORD).unwrap();
        assert_eq!(is_new(&store, id), !resumes);
        assert_eq!(std::fs::read(&marker).unwrap() == before, !resumes);
    }
}

#[test]
fn the_file_sits_beside_vault_home_and_the_vault_itself_is_not_touched() {
    let (_temp, store, id) = vault(5_000, 1_000);
    let path = seen_file(&store);
    let home = vault_home(&store.root).unwrap().to_path_buf();
    assert_eq!(path.parent(), home.parent());
    assert!(!path.starts_with(&home));
    let before = std::fs::read(store.root.join("manifest")).ok();
    store.mark_seen(&[id]).unwrap();
    store.mark_all_seen().unwrap();
    assert_eq!(std::fs::read(store.root.join("manifest")).ok(), before);
}

#[test]
fn asking_to_mark_needs_an_unlocked_vault_and_a_sane_number_of_ids() {
    let (_temp, store, id) = vault(5_000, 1_000);
    let too_many = vec![id; new_marker::MAX_OPENED + 1];
    assert!(matches!(
        store.mark_seen(&too_many),
        Err(VaultError::Invalid)
    ));
    assert!(is_new(&store, id));
    store.lock();
    assert!(matches!(store.mark_seen(&[id]), Err(VaultError::Locked)));
    assert!(matches!(store.mark_all_seen(), Err(VaultError::Locked)));
}

#[test]
fn the_state_is_per_vault_not_shared_by_two_vaults_on_one_device() {
    let (_a, one, id) = vault(5_000, 1_000);
    let (_b, two, other) = vault(5_000, 1_000);
    one.mark_all_seen().unwrap();
    assert!(!is_new(&one, id));
    assert!(is_new(&two, other));
    let context = |store: &VaultStore| {
        let guard = store.session();
        let unlocked = guard.as_ref().unwrap();
        let context: Context<'_> = store.new_marker_context(unlocked);
        (
            context.vault_id,
            marker_order::path_beside(context.vault_home.unwrap(), context.vault_id).unwrap(),
        )
    };
    assert_ne!(context(&one), context(&two));
}

#[test]
fn setting_the_vault_aside_removes_its_own_seen_file_and_no_other() {
    for locked in [false, true] {
        let (_temp, store, id) = vault(5_000, 1_000);
        assert!(is_new(&store, id));
        let path = seen_file(&store);
        assert!(path.exists());
        // Another vault's file, beside the same folder: it is not this vault's to remove.
        let other = path.with_file_name(new_marker::file_name(Uuid::new_v4()));
        std::fs::write(&other, b"another vault's").unwrap();
        if locked {
            store.lock();
        }
        store.reset().unwrap();
        assert!(!path.exists(), "locked: {locked}");
        assert!(other.exists(), "locked: {locked}");
    }
}

/// The slot of the open session (the tests' way in).
fn with_slot<R>(store: &VaultStore, then: impl FnOnce(&marker_order::Slot) -> R) -> R {
    let guard = store.session();
    then(&guard.as_ref().unwrap().new_marker)
}

#[test]
fn a_file_that_cannot_be_read_for_now_is_never_written_over_not_at_unlock_and_not_at_a_later_mark()
{
    let (_temp, store, id) = vault(5_000, 1_000);
    store.mark_seen(&[id]).unwrap();
    let path = seen_file(&store);
    let sealed = std::fs::read(&path).unwrap();
    // The next read of the file fails as an input or output error does (a permission would not
    // stop root): the session is read again, as an unlock reads it.
    with_slot(&store, |slot| {
        slot.make_unreadable_for_test(true);
        slot.forget_for_test();
    });
    // Until it can authenticate the marker again, the snapshot suppresses its labels.
    assert!(!is_new(&store, id));
    assert!(!store.snapshot().unwrap().new_marker_available);
    assert_eq!(std::fs::read(&path).unwrap(), sealed);
    assert!(matches!(store.mark_seen(&[id]), Err(VaultError::Storage)));
    assert!(matches!(store.mark_all_seen(), Err(VaultError::Storage)));
    assert_eq!(std::fs::read(&path).unwrap(), sealed);
    // When the file can be read again, its own history is what is read (not the "now" state).
    with_slot(&store, |slot| {
        slot.make_unreadable_for_test(false);
    });
    assert!(!is_new(&store, id));
    assert!(store.snapshot().unwrap().new_marker_available);
    assert_eq!(marker_state(&store).opened(), [id]);
}

#[test]
fn a_damaged_ordered_marker_is_left_untouched() {
    let (_temp, store, _id) = vault(5_000, 1_000);
    let path = seen_file(&store);
    std::fs::write(&path, b"not ours").unwrap();
    with_slot(&store, |slot| slot.forget_for_test());
    assert!(!store.snapshot().unwrap().new_marker_available);
    assert_eq!(std::fs::read(path).unwrap(), b"not ours");
}

#[test]
fn setting_a_locked_vault_aside_removes_the_file_of_every_header_candidate() {
    let (_temp, store, _id) = vault(5_000, 1_000);
    let path = seen_file(&store);
    let ids: Vec<Uuid> = {
        // The header's own id, as a locked vault reads it, and the file is there.
        read_header_files(&store.root)
            .candidates
            .iter()
            .map(|header| header.vault_id)
            .collect()
    };
    assert!(!ids.is_empty());
    assert!(path.exists());
    store.lock();
    // A second candidate's file (another id) beside it is not named by any header: it stays.
    let stranger = path.with_file_name(new_marker::file_name(Uuid::new_v4()));
    std::fs::write(&stranger, b"someone else's").unwrap();
    store.reset().unwrap();
    for id in ids {
        let home = vault_home(&store.root).unwrap();
        assert!(!new_marker::path_beside(home, id).unwrap().exists(), "{id}");
        assert!(
            !marker_order::path_beside(home, id).unwrap().exists(),
            "{id}"
        );
    }
    assert!(stranger.exists());
}

#[test]
fn a_clock_that_ran_ahead_does_not_hide_a_document_filed_after_mark_all() {
    let (_temp, store, id) = vault(u64::MAX - 1, 1_000);
    assert!(is_new(&store, id));
    store.mark_all_seen().unwrap();
    // The one that was marked stays seen.
    assert!(!is_new(&store, id));
    let later = filed_delivery(&store, 1);
    assert!(is_new(&store, later));
}
