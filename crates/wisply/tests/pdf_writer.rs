//! The PDF writer of the Firefox extension (extension/gecko-pdf.js), run in QuickJS: where the sheets end, and that the
//! file it writes holds together.

use rquickjs::{Context, Runtime};

fn answer(script: &str) -> String {
    let rt = Runtime::new().unwrap();
    let ctx = Context::full(&rt).unwrap();
    ctx.with(|ctx| {
        let writer = include_str!("../../../extension/gecko-pdf.js").replace("export ", "");
        ctx.eval::<(), _>(writer).unwrap();
        ctx.eval::<String, _>(script).unwrap()
    })
}

#[test]
fn a_cut_moves_up_to_the_next_gap_but_only_a_little() {
    let got = answer("JSON.stringify(cuts(3000, 1000, [[950, 1020], [930, 960], [1700, 2100], [2950, 2960]]))");
    assert_eq!(got, "[[0,930],[930,1930],[1930,2930],[2930,3000]]");
    assert_eq!(answer("String(cuts(1000000, 1000, []).length)"), "100");
    // A few empty pixels at the end of the page get no sheet of their own.
    assert_eq!(answer("JSON.stringify(cuts(2030, 1000, []))"), "[[0,1000],[1000,2000]]");
}

#[test]
fn the_file_points_at_its_own_objects_and_keeps_every_letter() {
    let file = answer(
        r#"const data = new Uint8Array([255, 216, 255, 192, 0, 11, 8, 0, 9, 0, 7, 3, 1, 34, 0, 255, 217]);
        const image = { data, x: 0, y: 0, w: 100, h: 100 };
        const page = { image, runs: [["Aβ😀", 1, 2, 10, 30]], links: [[0, 0, 5, 5, "https://a.example/(x)"]] };
        String.fromCharCode(...writePdf({ title: "T", width: 595, height: 842, pages: [page] }))"#,
    );
    assert!(file.starts_with("%PDF-1.5"));
    assert!(file.contains("/Width 7/Height 9/ColorSpace/DeviceRGB"));
    assert!(file.contains("<000100020003> Tj"));
    assert!(file.contains("<0002> <03b2>") && file.contains("<0003> <d83dde00>"));
    assert!(file.contains("/URI(https://a.example/\\(x\\))"));
    let bytes: Vec<u8> = file.chars().map(|c| c as u8).collect();
    let table = file.rsplit("startxref\n").next().and_then(|t| t.lines().next()).unwrap();
    let at: usize = table.parse().unwrap();
    assert!(bytes[at..].starts_with(b"xref\n"));
    let entries = file[file.rfind("\nxref\n").unwrap()..].lines().filter(|l| l.ends_with(" 00000 n "));
    for (i, line) in entries.enumerate() {
        let start: usize = line[..10].parse().unwrap();
        assert!(bytes[start..].starts_with(format!("{} 0 obj", i + 1).as_bytes()), "object {}", i + 1);
    }
}
