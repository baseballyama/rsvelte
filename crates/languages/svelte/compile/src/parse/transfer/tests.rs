use super::Builder;

/// `{"type":"A","start":0,"end":-1,"x":[true,null,"b",1.5],"y":{"type":"A"}}`, with `b` as oxc
/// writes a string.
fn written() -> super::Transfer {
    let mut out = Builder::new(0);
    out.object();
    out.key("type");
    out.kind("A");
    out.key("start");
    out.integer(0);
    out.key("end");
    out.literal("-1");
    out.key("x");
    out.array();
    out.boolean(true);
    out.null();
    out.staging_mut().print_str("\"b\"");
    out.settle();
    out.literal("1.5");
    out.end();
    out.key("y");
    out.object();
    out.key("type");
    out.kind("A");
    out.end();
    out.end();
    out.finish()
}

#[test]
fn a_tree_becomes_tokens_and_the_tables_of_its_literals_types_and_shapes() {
    let transfer = written().into_tables(0, 0);
    let shape = |id: u32| (id << 3) | 6;
    assert_eq!(
        transfer.tokens,
        [
            // The keys of the object that closes second, type A, 0 and the literal -1.
            shape(1),
            7,
            // The integer 0.
            3,
            4,
            // An array of four: true, null, the literals "b" and 1.5.
            (4 << 3) | 5,
            1,
            0,
            (1 << 3) | 4,
            (2 << 3) | 4,
            // The keys of the object that closes first, `type` alone, and type A again.
            shape(0),
            7,
        ]
    );
    assert_eq!(transfer.literals, r#"[-1,"b",1.5]"#);
    assert_eq!(transfer.kinds, r#"["A"]"#);
    assert_eq!(transfer.first, 0);
    assert_eq!(
        transfer.keys,
        r#"[["type"],["type","start","end","x","y"]]"#
    );
}

#[test]
fn a_reader_gets_only_the_keys_it_does_not_hold() {
    let first = written().into_tables(0, 0);
    let second = written().into_tables(first.epoch, 2);
    assert_eq!((second.epoch, second.first), (first.epoch, 2));
    assert_eq!(second.keys, "[]");
    assert_eq!(second.tokens, first.tokens);
    let elsewhere = written().into_tables(first.epoch + 1, 2);
    assert_eq!((elsewhere.first, elsewhere.keys), (0, first.keys));
}

#[test]
fn a_tree_prints_as_its_json() {
    assert_eq!(
        written().json(),
        r#"{"type":"A","start":0,"end":-1,"x":[true,null,"b",1.5],"y":{"type":"A"}}"#
    );
}

#[test]
fn what_is_taken_back_leaves_no_trace() {
    let mut out = Builder::new(0);
    out.array();
    let mark = out.mark();
    out.literal("\"gone\"");
    out.truncate(mark);
    out.literal("\"kept\"");
    out.end();
    let transfer = out.finish();
    assert_eq!(transfer.json(), r#"["kept"]"#);
    assert_eq!(transfer.into_tables(0, 0).literals, r#"["kept"]"#);
}

#[test]
fn of_an_object_only_one_field_is_kept() {
    let mut out = Builder::new(0);
    out.array();
    let mark = out.mark();
    out.object();
    out.key("loc");
    out.object();
    out.key("line");
    out.integer(1);
    out.end();
    out.key("name");
    out.literal("\"T\"");
    out.end();
    out.keep_field(mark, "name");
    out.end();
    assert_eq!(out.finish().json(), r#"["T"]"#);
}

#[test]
fn the_same_text_at_two_places_is_one_key_and_one_type() {
    let elsewhere = |text: &str| -> &'static str { Box::leak(text.to_owned().into_boxed_str()) };
    let mut out = Builder::new(0);
    out.array();
    for (key, kind) in [("type", "A"), (elsewhere("type"), elsewhere("A"))] {
        out.object();
        out.key(key);
        out.kind(kind);
        out.end();
    }
    out.object();
    out.dynamic_key("type");
    out.kind("A");
    out.end();
    out.end();
    let tables = out.finish().into_tables(0, 0);
    assert_eq!(tables.kinds, r#"["A"]"#);
    assert_eq!(tables.keys, r#"[["type"]]"#);
}

#[test]
fn values_written_after_a_closed_object_join_it_where_it_ended() {
    let mut out = Builder::new(0);
    out.array();
    let at = out.len();
    out.object();
    out.key("a");
    out.integer(1);
    let (close, shape) = (out.len(), out.open_shape());
    out.end();
    out.integer(2);
    let from = out.len();
    out.reopen(shape);
    out.key("b");
    out.integer(3);
    let shape = out.close_reopened();
    out.reshape(at, shape);
    let inserted = out.cut(from);
    out.splice(at, vec![(close, 0, inserted)]);
    out.end();
    assert_eq!(out.finish().json(), r#"[{"a":1,"b":3},2]"#);
}

#[test]
fn insertions_at_one_place_keep_their_order() {
    let integer = |number: u32| (number << 3) | 3;
    let mut out = Builder::new(0);
    out.array();
    out.integer(1);
    out.integer(4);
    out.end();
    let place = out.len() - 1;
    out.splice(
        1,
        vec![(place, 2, vec![integer(3)]), (place, 1, vec![integer(2)])],
    );
    let tables = out.finish().into_tables(0, 0);
    assert_eq!(tables.tokens[1..], [1, 2, 3, 4].map(integer));
}
