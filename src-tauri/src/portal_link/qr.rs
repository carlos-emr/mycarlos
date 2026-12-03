//! The portal's link QR code (#639): what a phone's camera may fill into the Connect form.
//!
//! The portal draws a QR whose bytes are one JCS-canonical JSON object with exactly five members
//! (`code`, `link_id`, `portal_url`, `typ`, `v`) and no patient data (`carlos_patient_portal/
//! mycarlos_qr.py`, `link_qr_payload`; the frozen, unsigned v1 format). This reads those bytes
//! strictly, on the native side, so the page only ever fills two fields from a payload that has
//! already passed:
//!
//! - the bytes are valid UTF-8 of at most 4096 bytes, with no byte-order mark, no space around them
//!   and nothing after the object;
//! - serializing the five members again, in JCS order and with the canonical string escapes, gives
//!   the same bytes: this refuses a member in another order, a repeated member (also refused while
//!   reading), whitespace, an alternate escape (`t` for `t`), a number written as `1.0` or
//!   `1e0`, and a lone surrogate (reading refuses it);
//! - `typ` is `mycarlos-link` and `v` is the integer 1, nothing else;
//! - `link_id` is 8 characters and `code` is 10, in the link-code alphabet with no alias (an
//!   `I`, `L`, `O` or a lower-case letter is refused here, where a typed code would be mapped);
//! - `portal_url` is at most 1024 bytes, starts with `https://`, has no control character, no
//!   backslash and no space around it, and then passes the same `normalize_portal` a typed address
//!   does (https only, no user name, query or fragment, at most 1024 bytes once canonical).
//!
//! What comes out is the canonical portal address and the code in the form the portal shows it
//! (`FAKE0001-FAKE7-Q2M4K`). Never a URL to open: a scanned code is only ever put in two fields, and
//! nothing is sent until the patient taps Connect. Any failure is the one `NotALinkCode`, so the
//! page can say one plain thing and nothing about which rule refused.

use serde::{Deserialize, Serialize};
use zeroize::Zeroize;

use super::{normalize_portal, LinkError, MAX_PORTAL_UTF8_BYTES};

/// The most bytes a link QR may hold (the producer's own cap).
pub const MAX_LINK_QR_BYTES: usize = 4096;
const TYP: &str = "mycarlos-link";
const LINK_ID_LEN: usize = 8;
const CODE_LEN: usize = 10;
const ALPHABET: &[u8] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// The only error: the bytes are not the portal's link QR (or it is not a valid one).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotALinkCode;

impl From<NotALinkCode> for LinkError {
    fn from(_: NotALinkCode) -> Self {
        LinkError::InvalidQr
    }
}

/// What the Connect form is filled with. The code is a secret that works once for ten minutes: it
/// is wiped when this is dropped.
#[derive(PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScannedLink {
    /// The canonical portal address, as `normalize_portal` gives it.
    pub portal_url: String,
    /// The link id and the code in the groups the portal shows: `FAKE0001-FAKE7-Q2M4K`.
    pub code: String,
}

/// The code never appears in a debug print or a log line.
impl std::fmt::Debug for ScannedLink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ScannedLink")
            .field("portal_url", &self.portal_url)
            .field("code", &"<redacted>")
            .finish()
    }
}

impl Drop for ScannedLink {
    fn drop(&mut self) {
        self.code.zeroize();
    }
}

/// The five members, in the order the producer writes them (JCS: sorted by name).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Wire {
    code: String,
    link_id: String,
    portal_url: String,
    typ: String,
    v: u64,
}

/// The bytes the producer would write for these members: JCS order, no space, and the string
/// escapes JCS has (`"`, `\`, and control characters as `\b \f \n \r \t` or `\u00xx` in lower case).
/// `serde_json` writes exactly those for a string, and leaves every other character as it is.
fn canonical(wire: &Wire) -> Option<String> {
    let string = |value: &str| serde_json::to_string(value).ok();
    Some(format!(
        "{{\"code\":{},\"link_id\":{},\"portal_url\":{},\"typ\":{},\"v\":{}}}",
        string(&wire.code)?,
        string(&wire.link_id)?,
        string(&wire.portal_url)?,
        string(&wire.typ)?,
        wire.v
    ))
}

fn in_alphabet(text: &str, length: usize) -> bool {
    text.len() == length && text.bytes().all(|b| ALPHABET.contains(&b))
}

/// Reads the bytes a scanner returned. See the module text for every rule.
pub fn parse_link_qr(payload: &[u8]) -> Result<ScannedLink, NotALinkCode> {
    if payload.len() > MAX_LINK_QR_BYTES {
        return Err(NotALinkCode);
    }
    let text = std::str::from_utf8(payload).map_err(|_| NotALinkCode)?;
    // The reader refuses a repeated or unknown member, a missing one, a member of another type
    // (`"v":true`, `"v":"1"`, `"v":1.0`, `"v":1e0`), a lone surrogate and anything after the object.
    let mut wire: Wire = serde_json::from_str(text).map_err(|_| NotALinkCode)?;
    // From here on the code is a secret: it is wiped on every way out.
    let result = check(&wire, text);
    wire.code.zeroize();
    result
}

fn check(wire: &Wire, text: &str) -> Result<ScannedLink, NotALinkCode> {
    // The same bytes again, so that order, white space and alternate escapes cannot differ.
    if canonical(wire).as_deref() != Some(text) {
        return Err(NotALinkCode);
    }
    if wire.typ != TYP
        || wire.v != 1
        || !in_alphabet(&wire.link_id, LINK_ID_LEN)
        || !in_alphabet(&wire.code, CODE_LEN)
    {
        return Err(NotALinkCode);
    }
    let url = wire.portal_url.as_str();
    if !url.starts_with("https://")
        || url.len() > MAX_PORTAL_UTF8_BYTES
        || url != url.trim()
        || url.contains('\\')
        || url.chars().any(|c| (c as u32) < 32 || c as u32 == 127)
    {
        return Err(NotALinkCode);
    }
    let portal_url = normalize_portal(url).map_err(|_| NotALinkCode)?;
    Ok(ScannedLink {
        portal_url,
        code: format!("{}-{}-{}", wire.link_id, &wire.code[..5], &wire.code[5..]),
    })
}

#[cfg(test)]
mod tests;

// (The reader is wired to a command in `lib.rs`, `vault_portal_parse_link_qr`; this module has no
// state and no I/O.)
