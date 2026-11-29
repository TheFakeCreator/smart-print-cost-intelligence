use axum::body::Body;
use axum::http::{Request, StatusCode};
use spci_core::JobTicket;
use spci_ipp::ipp_codec::{
    OP_GET_PRINTER_ATTRIBUTES, OP_PRINT_JOB, TAG_END_OF_ATTRS, TAG_JOB_ATTRS,
    TAG_OPERATION_ATTRS, VAL_INTEGER, VAL_KEYWORD, VAL_NAME_WITHOUT_LANG,
};
use spci_ipp::ipp_router;
use tower::ServiceExt;

#[tokio::test]
async fn ipp_server_handles_get_attributes_and_persists_print_job() {
    let temp_dir = std::env::temp_dir().join(format!("spci_ipp_test_{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&temp_dir).unwrap();

    let app = ipp_router(temp_dir.clone(), "ipp://127.0.0.1:6310/ipp/print".into());

    // 1. Get-Printer-Attributes
    let attr_req = vec![
        2, 0,
        (OP_GET_PRINTER_ATTRIBUTES >> 8) as u8, (OP_GET_PRINTER_ATTRIBUTES & 0xff) as u8,
        0, 0, 0, 1,
        TAG_OPERATION_ATTRS,
        TAG_END_OF_ATTRS,
    ];
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/ipp/print")
                .header("content-type", "application/ipp")
                .body(Body::from(attr_req))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    // 2. Print-Job with copies=2 and two-sided-long-edge
    let mut print_req = vec![
        2, 0,
        (OP_PRINT_JOB >> 8) as u8, (OP_PRINT_JOB & 0xff) as u8,
        0, 0, 0, 2,
        TAG_OPERATION_ATTRS,
    ];
    // job-name
    print_req.push(VAL_NAME_WITHOUT_LANG);
    print_req.extend_from_slice(&8u16.to_be_bytes());
    print_req.extend_from_slice(b"job-name");
    print_req.extend_from_slice(&11u16.to_be_bytes());
    print_req.extend_from_slice(b"invoice.pdf");

    print_req.push(TAG_JOB_ATTRS);
    // copies = 2
    print_req.push(VAL_INTEGER);
    print_req.extend_from_slice(&6u16.to_be_bytes());
    print_req.extend_from_slice(b"copies");
    print_req.extend_from_slice(&4u16.to_be_bytes());
    print_req.extend_from_slice(&2i32.to_be_bytes());
    // sides = two-sided-long-edge
    print_req.push(VAL_KEYWORD);
    print_req.extend_from_slice(&5u16.to_be_bytes());
    print_req.extend_from_slice(b"sides");
    print_req.extend_from_slice(&19u16.to_be_bytes());
    print_req.extend_from_slice(b"two-sided-long-edge");

    print_req.push(TAG_END_OF_ATTRS);
    print_req.extend_from_slice(b"%PDF-1.4\n%%EOF\n");

    let resp2 = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/ipp/print")
                .header("content-type", "application/ipp")
                .body(Body::from(print_req))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp2.status(), StatusCode::OK);

    // Verify .pdf and .json files were persisted
    let entries: Vec<_> = std::fs::read_dir(&temp_dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert_eq!(entries.len(), 2);

    let json_path = entries.iter().find(|p| p.extension().unwrap() == "json").unwrap();
    let ticket: JobTicket = serde_json::from_str(&std::fs::read_to_string(json_path).unwrap()).unwrap();
    assert_eq!(ticket.document_name, "invoice.pdf");
    assert_eq!(ticket.copies, 2);
    assert!(ticket.duplex);

    let _ = std::fs::remove_dir_all(&temp_dir);
}
