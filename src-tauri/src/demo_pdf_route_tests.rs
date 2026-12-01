//! Manual, model-free first half of the demo letters' route (19 Nov 2026): real FAKE PDFs through the app's own
//! document-text command, as the reader asks it before a summary. Linux test builds only; never run in CI.
//!
//! Each PDF is imported into a scratch FAKE vault, and `vault_document_text` reads it with the PDF helper bound to a
//! given build of the app (`pdf_view::extraction_testing`). Its pages go, unchanged (as `localModel.ts` sends them
//! to `ai_summarize`), into a document the evaluation harness reads: `<out>/<id>.json` = `{"id","lang","pages"}`.
//! Prints counts only: pages, characters per page, and the empty, cut and failed pages.
//!
//! Left out against the installed app: the webview (`documentText.ts` keeps the pages as read), the vault's own
//! unlock and the reader screen, and on Windows the Windows PDF helper and its sandbox.

use super::*;
use std::path::PathBuf;

#[test]
#[ignore = "manual: FAKE PDFs (MYCARLOS_DEMO_PDFS=id=path ...), a built app as PDF helper (MYCARLOS_DEMO_PDF_HELPER) and an output folder (MYCARLOS_DEMO_OUT)"]
fn demo_pdfs_through_the_real_document_text_command() {
    let helper = PathBuf::from(
        std::env::var_os("MYCARLOS_DEMO_PDF_HELPER").expect("MYCARLOS_DEMO_PDF_HELPER"),
    );
    assert!(
        helper.is_absolute() && helper.is_file(),
        "{}",
        helper.display()
    );
    let out = PathBuf::from(std::env::var_os("MYCARLOS_DEMO_OUT").expect("MYCARLOS_DEMO_OUT"));
    std::fs::create_dir_all(&out).unwrap();
    let pdfs = std::env::var("MYCARLOS_DEMO_PDFS").expect("MYCARLOS_DEMO_PDFS");
    let scratch = tempfile::tempdir().unwrap();
    let store = Arc::new(VaultStore::new(scratch.path().join("FAKE-vault")));
    store
        .create("river-azimuth-cobalt-sparrow-934", "FAKE Demo Person", 1)
        .unwrap();
    let profile = store.snapshot().unwrap().profiles[0].id;
    let picks = Arc::new(PendingPicks::default());
    let app = tauri::test::mock_builder()
        .manage(vault_source::StoreHandle::single(Arc::clone(&store)))
        .manage(Arc::clone(&picks))
        .build(production_context())
        .unwrap();
    for (index, pair) in pdfs.split_whitespace().enumerate() {
        let (id, path) = pair.split_once('=').expect("id=path");
        let name = std::path::Path::new(path)
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        assert!(name.starts_with("FAKE"), "FAKE documents only: {name}");
        let record = store
            .import(
                profile,
                vec![],
                vec![vault::ImportSource {
                    display_name: name.clone(),
                    reader: Box::new(std::io::Cursor::new(std::fs::read(path).unwrap())),
                }],
                index as u64 * 20 + 2,
            )
            .unwrap()
            .imported[0];
        let reader = Uuid::new_v4();
        let selected = pdf_view::extraction_testing::bind(reader, helper.clone());
        let text = tauri::async_runtime::block_on(vault_document_text(
            app.state(),
            app.state(),
            DocumentTextRequest {
                record_id: record,
                read_id: reader,
                password: None,
            },
        ))
        .unwrap_or_else(|_| panic!("the document-text command failed for {name}"));
        assert!(selected.selections() >= 1, "the bound helper read {name}");
        println!(
            "DEMO-PDF {id} ({name}): page_count {}, pages {}, characters per page {:?}, empty {:?}, cut {:?}, failed {:?}, truncated {}",
            text.page_count,
            text.pages.len(),
            text.pages.iter().map(|page| page.text.chars().count()).collect::<Vec<_>>(),
            text.empty_pages,
            text.cut_pages,
            text.failed_pages,
            text.truncated,
        );
        let document = serde_json::json!({
            "id": id,
            "lang": "en",
            "pages": text.pages.iter().map(|page| serde_json::json!({ "index": page.index, "text": page.text })).collect::<Vec<_>>(),
        });
        std::fs::write(
            out.join(format!("{id}.json")),
            serde_json::to_vec_pretty(&document).unwrap(),
        )
        .unwrap();
    }
}
