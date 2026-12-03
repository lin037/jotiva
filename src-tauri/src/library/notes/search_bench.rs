// Run with pnpm test:performance:search. Setup and disk I/O are outside the measured intervals.
use super::*;
use std::time::Instant;

#[test]
#[ignore]
fn search_index_workload() {
    let folder = std::env::temp_dir().join(format!("jot-search-bench-{}", uuid::Uuid::new_v4()));
    let body = "MixedCase 正文与代码 let VALUE = 42;\n".repeat(1536);
    let input: Vec<_> = (1..=512)
        .map(|id| Note {
            id,
            version: 1,
            updated: id,
            source: "Workspace".into(),
            markdown: format!("# Document {id}\n\n{body}\nunique-{id}."),
            name: None,
            origin: None,
            location: None,
            file: Some(format!("document-{id}.md").into()),
        })
        .collect();
    let bytes = input.iter().map(|note| note.markdown.len()).sum::<usize>();
    let mut index_ms = Vec::new();
    for round in 0..6 {
        for serial in [round % 2 == 0, round % 2 != 0] {
            let mut notes = Notes::load(folder.join("notes")).unwrap();
            let batch = input.clone();
            let start = Instant::now();
            if serial {
                for note in batch {
                    notes.insert(note, None);
                }
            } else {
                notes.restore_notes(batch).unwrap();
            }
            let restored = start.elapsed();
            if !serial {
                index_ms.push(restored.as_secs_f64() * 1000.0);
            }
            let start = Instant::now();
            let page = notes.list("", 0, None);
            assert_eq!(page.items.len(), 40);
            assert!(page.more);
            let empty = start.elapsed();
            let start = Instant::now();
            let page = notes.search("UNIQUE-1.", None, 0);
            assert_eq!(page.documents.len(), 1);
            assert_eq!(page.documents[0].id, 1);
            let first = start.elapsed();
            let start = Instant::now();
            assert!(notes.search("absent query", None, 0).documents.is_empty());
            let miss = start.elapsed();
            println!(
                "search benchmark serial={serial} bytes={bytes} restore_us={} list_us={} first_us={} miss_us={}",
                restored.as_micros(),
                empty.as_micros(),
                first.as_micros(),
                miss.as_micros()
            );
        }
    }
    fs::remove_dir_all(folder).unwrap();
    if let Ok(value) = std::env::var("JOT_QA_MAX_INDEX_MS") {
        let limit: f64 = value.parse().expect("JOT_QA_MAX_INDEX_MS must be a number");
        assert!(limit.is_finite() && limit > 0.0);
        index_ms.sort_by(f64::total_cmp);
        let median = (index_ms[2] + index_ms[3]) / 2.0;
        assert!(
            median <= limit,
            "index median {median:.1} ms exceeds {limit} ms"
        );
    }
}
