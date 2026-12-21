use super::*;

#[test]
fn grid_layout_and_mode_indices_match_qml() {
    assert_eq!(ITEMS.len(), 7);
    assert_eq!(ITEMS[2], ItemKind::Separator);
    assert_eq!(
        RecordMode::from_grid_index(DEFAULT_MODE_INDEX),
        Some(RecordMode::Region)
    );
    assert_eq!(RecordMode::from_grid_index(4), Some(RecordMode::Window));
    assert_eq!(RecordMode::from_grid_index(5), Some(RecordMode::Screen));
    assert_eq!(RecordMode::from_grid_index(6), Some(RecordMode::Portal));
    assert_eq!(next_valid(1, 1), 3);
    assert_eq!(next_valid(3, -1), 1);
    assert_eq!(RecordMode::Portal.as_str(), "portal");
}

#[test]
fn formats_region_and_parses_hypr_clients() {
    assert_eq!(format_region_str(-1920, 20, 800, 600), "800x600+-1920+20");
    // pinned kept anywhere (id 3), other-workspace dropped (id 2), zero
    // unmapped client is kept (strict 1:1).
    let clients = r#"[
        {"at":[10,20],"size":[800,600],"mapped":true,"workspace":{"id":1}},
        {"at":[0,0],"size":[0,100],"mapped":true,"workspace":{"id":1}},
        {"at":[50,50],"size":[200,200],"mapped":false,"workspace":{"id":1}},
        {"at":[70,70],"size":[300,300],"mapped":true,"workspace":{"id":2}},
        {"at":[80,80],"size":[100,100],"mapped":true,"pinned":true,"workspace":{"id":3}}
    ]"#;
    assert_eq!(
        parse_clients_json(clients, &[1]),
        vec![
            WindowRect {
                x: 10,
                y: 20,
                w: 800,
                h: 600,
            },
            WindowRect {
                x: 50,
                y: 50,
                w: 200,
                h: 200,
            },
            WindowRect {
                x: 80,
                y: 80,
                w: 100,
                h: 100,
            },
        ]
    );
    let fallback = r#"[{"at":[5,5],"size":[50,50],"workspace_id":2}]"#;
    assert_eq!(
        parse_clients_json(fallback, &[2]),
        vec![WindowRect {
            x: 5,
            y: 5,
            w: 50,
            h: 50,
        }]
    );
}
