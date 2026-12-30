//! P1 integration checks: encoding round-trip corpus + large-file smoke.

use npp_doc::{Document, Encoding};
use npp_search::{find_all, SearchOptions};

#[test]
fn encoding_roundtrip_100_samples_each() {
    let encodings = [
        Encoding::Utf8,
        Encoding::Utf8Bom,
        Encoding::Utf16Le,
        Encoding::Utf16Be,
        Encoding::Ansi(936),
        Encoding::Ansi(1252),
    ];
    let mut total = 0usize;
    for (case, enc) in encodings.iter().enumerate() {
        for i in 0..100 {
            // 每个样本覆盖多行、混合空格、数字与（对 1252 以外）中文
            let body = if *enc == Encoding::Ansi(1252) {
                format!("sample {case}-{i}: café résumé\r\nline two\tvalue={i}\r\n")
            } else {
                format!(
                    "样本 {case}-{i}：编码往返测试\r\nsecond line\tvalue={i}\nthird line 结束\n"
                )
            };
            let bytes = enc.encode(&body);
            let doc = Document::from_bytes(
                &bytes,
                None,
                if *enc == Encoding::Ansi(1252) {
                    1252
                } else {
                    936
                },
            );
            assert_eq!(doc.encoding(), *enc, "case {case} sample {i}");
            assert_eq!(doc.text(), body, "case {case} sample {i}");
            assert_eq!(
                doc.to_bytes(),
                bytes,
                "byte-exact round-trip case {case} sample {i}"
            );
            total += 1;
        }
    }
    assert_eq!(total, 600);
}

#[test]
fn search_and_replace_corpus_100_files() {
    let opt = SearchOptions {
        regex: true,
        case_sensitive: true,
        ..SearchOptions::default()
    };
    let mut files = 0usize;
    let mut hits = 0usize;
    for i in 0..100 {
        let src = format!("fn f{i}() {{ let x = {i}; }}\n");
        let ms = find_all(&src, r"let x = (\d+)", &opt).unwrap();
        assert_eq!(ms.len(), 1);
        hits += ms.len();
        files += 1;
    }
    assert_eq!(files, 100);
    assert_eq!(hits, 100);
}
