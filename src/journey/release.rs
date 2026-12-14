//! K07: coverage inventory, not an approval engine. Reviewers supply an
//! observation and a failing control for every row on the same revision.
use std::collections::BTreeMap;

const PLAN: &str = include_str!("../../CITYLIFE-LANES.md");

fn inventory() -> BTreeMap<&'static str, &'static str> {
    let mut rows = BTreeMap::new();
    for line in PLAN.lines() {
        let mut cells = line.split('|').skip(1).map(str::trim);
        let Some(id) = cells.next() else { continue };
        if matches!(id.as_bytes(), [b'A'..=b'K', b'0'..=b'9', b'0'..=b'9']) {
            let task = cells.nth(2).expect("missing acceptance criteria");
            assert!(
                !task.is_empty() && rows.insert(id, task).is_none(),
                "bad lane {id}"
            );
        }
    }
    rows
}

// TSV, no header: ID, revision, reviewer, positive evidence, negative evidence,
// result. Deliberately reject blank fields, duplicates and silent deferrals.
fn missing(mut rows: BTreeMap<&str, &str>, revision: &str, report: &str) -> Result<(), String> {
    for row in report.lines() {
        let fields: Vec<_> = row.split('\t').map(str::trim).collect();
        let [id, rev, reviewer, positive, negative, "reviewed"] = fields[..] else {
            return Err(format!("incomplete or failed review: {row}"));
        };
        if rev != revision
            || reviewer.is_empty()
            || positive.is_empty()
            || negative.is_empty()
            || positive == negative
            || rows.remove(id).is_none()
        {
            return Err(format!("stale, duplicate or incomplete evidence: {row}"));
        }
    }
    if rows.is_empty() {
        Ok(())
    } else {
        Err(format!("unreviewed: {:?}", rows.keys()))
    }
}

#[test]
fn release_inventory_rejects_missing_stale_and_duplicate_rows() {
    let rows = inventory();
    for (letter, count) in ('A'..='K').zip([4, 10, 14, 7, 7, 8, 9, 11, 4, 6, 7]) {
        for n in 1..=count {
            assert!(rows.contains_key(format!("{letter}{n:02}").as_str()));
        }
    }
    let row = "K03\tbuild1\tviewer\tstation walk\tconfusing curb\treviewed\n";
    let only = BTreeMap::from([("K03", "blind review")]);
    assert!(missing(only.clone(), "build1", row).is_ok());
    assert!(missing(rows, "build1", row).is_err());
    assert!(missing(only.clone(), "build2", row).is_err());
    assert!(missing(only.clone(), "build1", &row.repeat(2)).is_err());
    assert!(missing(only, "build1", &row.replace("reviewed", "blocked")).is_err());
}

#[test]
#[ignore = "print the independent review checklist; optionally check completed evidence"]
fn release_review() {
    let rows = inventory();
    for (id, task) in &rows {
        println!("{id}\t{task}");
    }
    let Some(path) = std::env::var_os("GTT_CITYLIFE_REVIEW") else {
        println!(
            "Checklist only: all {} lanes require independent review",
            rows.len()
        );
        return;
    };
    let revision =
        std::env::var("GTT_CITYLIFE_REVISION").expect("supply reviewed checkout identity");
    assert!(!revision.trim().is_empty());
    let report = std::fs::read_to_string(path).unwrap();
    missing(rows, &revision, &report).unwrap();
    println!(
        "Evidence fields present; verify observations, actual routes and manual review separately."
    );
}
