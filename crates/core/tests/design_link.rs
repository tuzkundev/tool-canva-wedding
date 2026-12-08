use wedding_core::canva::design_link::parse_design_id;

#[test]
fn extracts_design_id_from_edit_and_view_links() {
    assert_eq!(parse_design_id("https://www.canva.com/design/DAGabc123XY/edit").as_deref(), Some("DAGabc123XY"));
    assert_eq!(parse_design_id("https://www.canva.com/design/DAGabc123XY/aBcD-efg/view?utm_content=x").as_deref(), Some("DAGabc123XY"));
    assert_eq!(parse_design_id("  canva.com/design/DAG_x-9yz1/edit ").as_deref(), Some("DAG_x-9yz1"));
}

#[test]
fn accepts_raw_design_id_and_rejects_junk() {
    assert_eq!(parse_design_id("DAGabc123XY").as_deref(), Some("DAGabc123XY"));
    assert_eq!(parse_design_id("https://example.com/foo"), None);
    assert_eq!(parse_design_id(""), None);
}
