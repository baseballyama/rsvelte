use super::*;

fn syntax_tree(source: &str) -> String {
    parse(source, false).expect("parses").json()
}

#[test]
fn a_script_takes_only_its_own_comments() {
    let script = |json: &str, key: &str| {
        let start = json.find(key).expect("the script");
        let end = json[start..].find("\"module\":{").filter(|&at| at > 0);
        json[start..end.map_or(json.len(), |at| start + at)].to_owned()
    };
    let json = syntax_tree("<script module>// m\n</script>\n<script>let a = 1;</script>");
    assert!(!script(&json, "\"instance\":{").contains("Comments"));
    let json = syntax_tree("<p>{/* m */ x}</p>\n<script>let a = 1;</script>");
    assert!(!script(&json, "\"instance\":{").contains("Comments"));
    let json = syntax_tree("<script>// i\nlet a = 1;</script>\n<script module>let m;</script>");
    assert!(script(&json, "\"instance\":{").contains("Comments"));
    assert!(!script(&json, "\"module\":{").contains("Comments"));
}

#[test]
fn a_script_takes_every_markup_comment_before_it_and_a_style_the_nearest() {
    let json = syntax_tree("<!-- a -->\n<!-- b --><script>let x;</script>");
    assert!(json.contains(concat!(
        r#""leadingComments":[{"type":"Line","value":" a ","start":0,"end":10},"#,
        r#"{"type":"Line","value":" b ","start":11,"end":21}]"#
    )));
    // Positions count characters, and an element ends the run.
    let json = syntax_tree("<!-- é -->\n<p></p><!-- c --> <script>let x;</script>");
    assert!(
        json.contains(r#""leadingComments":[{"type":"Line","value":" c ","start":18,"end":28}]"#)
    );
    let json = syntax_tree("<!-- s --><!-- t --><style></style>");
    assert!(json.contains(r#""comment":{"type":"Comment","start":10,"end":20,"#));
}

#[test]
fn a_stylesheet_comment_in_a_value_has_its_place_and_a_string_or_url_holds_none() {
    let json = syntax_tree(r#"<style>p { font-family: "a" /* c */ serif; }</style>"#);
    assert!(json.contains(r#""value":"\"a\"  serif""#));
    assert!(json.contains(r#""value":" c ","start":28,"end":35,"position":4"#));
    let json = syntax_tree(r#"<style>p { content: "/* no */"; background: url(/*x*/a) }</style>"#);
    assert!(json.contains(r#""value":"\"/* no */\"""#));
    assert!(json.contains(r#""value":"url(/*x*/a)""#));
    assert!(json.contains(r#""comments":[]"#));
    let json = syntax_tree("<style>p { margin: é/*0*/ 😀/*1*/ c/*2*/ /*3*/d; }</style>");
    for (comment, place) in [("0", 1), ("1", 4), ("2", 6), ("3", 7)] {
        let start = json
            .find(&format!(r#""value":"{comment}","#))
            .expect(comment);
        let position = json[start..]
            .split(r#""position":"#)
            .nth(1)
            .expect("placed");
        assert!(
            position.starts_with(&place.to_string()),
            "{comment}: {position}"
        );
    }
}

#[test]
fn a_script_takes_no_markup_comment_across_another_script() {
    let json = syntax_tree("<!-- a -->\n<script module>let m;</script>\n<script>let a;</script>");
    let instance = &json[json.find("\"instance\":{").expect("an instance")..];
    assert!(!instance[..instance.find("\"module\":{").expect("a module")].contains("Comments"));
    assert!(
        json.contains(r#""leadingComments":[{"type":"Line","value":" a ","start":0,"end":10}]"#)
    );
}

#[test]
fn a_typescript_each_expression_ends_its_loose_operators_at_a_context_read_as_a_type() {
    let positions = |start: u32, end: u32, located_end: u32| {
        let at = |column: u32| format!(r#"{{"line":1,"column":{column}}}"#);
        let (from, to) = (at(start), at(located_end));
        format!(r#""start":{start},"end":{end},"loc":{{"start":{from},"end":{to}}}"#)
    };
    let typescript = |each: &str| syntax_tree(&format!("<script lang=\"ts\"></script>{each}"));
    // The expression's `end` is set again, but neither its `loc` nor the node inside it.
    let json = typescript("{#each a || b && c as e}{/each}");
    assert!(json.contains(&positions(39, 50, 50)));
    assert!(json.contains(&positions(34, 45, 50)));
    // A default is no type, and parentheses keep the operator whole.
    assert!(typescript("{#each a || b as { x = 1 }}{/each}").contains(&positions(34, 40, 40)));
    assert!(typescript("{#each (a || b) as e}{/each}").contains(&positions(35, 41, 41)));
    assert!(syntax_tree("{#each a || b as e}{/each}").contains(&positions(7, 13, 13)));
}

#[test]
fn a_byte_order_mark_moves_no_position() {
    assert_eq!(syntax_tree("\u{feff}<p></p>"), syntax_tree("<p></p>"));
}

#[test]
fn the_loose_parser_reads_a_component_being_typed() {
    let source = "<div>{a.}<span>";
    parse(source, false).unwrap_err();
    let json = parse(source, true).expect("parses loosely").json();
    // The expression it cannot read has no name and no `loc`.
    assert!(json.contains(r#""expression":{"type":"Identifier","name":"","start":6,"end":8}"#));
    // The innermost open element ends with the component, and the one around it at -1.
    assert!(json.contains(r#""type":"RegularElement","start":0,"end":-1,"#));
    assert!(json.contains(r#""type":"RegularElement","start":9,"end":15,"#));
}

#[test]
fn the_loose_parser_reads_what_upstream_reads_of_an_unfinished_tag() {
    let loose = |source: &str| parse(source, true).expect("parses loosely").json();
    // A textarea keeps no text that runs to the end.
    assert!(
        loose("<textarea>a{b}c").contains(
            r#""fragment":{"type":"Fragment","nodes":[{"type":"Text","start":10,"end":11,"#
        )
    );
    // A snippet without its name or its parameters.
    assert!(loose("{#snippet s}x{/snippet}").contains(r#""parameters":[]"#));
    assert!(
        loose("{#snippet }x{/snippet}")
            .contains(r#""expression":{"type":"Identifier","name":"","start":10,"end":10,"loc""#)
    );
    // `let` as a name is a declaration upstream cannot read.
    assert!(loose("{let}").contains(r#""type":"DeclarationTag""#));
    // An await expression that took the `then`.
    assert!(
        loose("{#await a. then b}{/await}").contains(r#""value":{"type":"Identifier","name":"b""#)
    );
    // A value cut off by the end of the input.
    assert!(loose("<div a={b}").contains(r#""type":"ExpressionTag","start":7,"end":10,"#));
}

#[test]
fn a_script_attribute_value_without_its_closing_quote_drops_its_last_character() {
    // Upstream's `regex_attribute_value` reads `"ts` as the unquoted text and drops both ends.
    let json = syntax_tree("<script lang=\"ts>x</script>");
    assert!(json.contains(r#""value":[{"start":14,"end":15,"type":"Text","raw":"t","data":"t"}]"#));
    parse("<script lang= \"ts\"></script>", false).expect("whitespace may follow the `=`");
}

#[test]
fn parse_has_stack_for_deep_markup() {
    let deep = || {
        let source = format!("{}{}", "<div>".repeat(10_000), "</div>".repeat(10_000));
        assert!(syntax_tree(&source).starts_with('{'));
    };
    // Rust's default stack, whatever `RUST_MIN_STACK` says.
    let thread = std::thread::Builder::new().stack_size(2 << 20).spawn(deep);
    thread.expect("a thread").join().expect("no panic");
}

#[test]
fn an_accessor_property_with_a_definite_assignment_assertion_parses() {
    let json = syntax_tree("<script lang=\"ts\">class C { static accessor z!: number; }</script>");
    assert!(json.contains("\"definite\":true"), "{json}");
}

#[test]
fn an_abstract_or_accessor_member_is_a_plain_member_with_its_modifier() {
    let source = "<script lang=\"ts\">abstract class A { abstract m(): void; abstract p: number; \
                  accessor q = 1; abstract accessor r: string; }</script>";
    let tree: serde_json::Value = serde_json::from_str(&syntax_tree(source)).expect("JSON");
    let members = &tree["instance"]["content"]["body"][0]["body"]["body"];
    let shape = |index: usize| {
        let member = &members[index];
        (
            member["type"].as_str().expect("a type"),
            member.get("abstract").is_some(),
            member.get("accessor").is_some(),
        )
    };
    assert_eq!(shape(0), ("MethodDefinition", true, false));
    assert_eq!(shape(1), ("PropertyDefinition", true, false));
    assert_eq!(shape(2), ("PropertyDefinition", false, true));
    assert_eq!(shape(3), ("PropertyDefinition", true, true));
}

#[test]
fn a_class_method_holds_its_type_parameters_and_its_function_starts_at_its_parameters() {
    let source = "<script lang=\"ts\">class C { m</* c */ T> (a: T) {} }\
                  const o = { n<T>() {} };</script>";
    let tree: serde_json::Value = serde_json::from_str(&syntax_tree(source)).expect("JSON");
    let body = &tree["instance"]["content"]["body"];
    let method = &body[0]["body"]["body"][0];
    let at = |text: &str| source.find(text).expect("in the source");
    assert_eq!(method["typeParameters"]["start"], at("</*"));
    assert_eq!(method["value"]["start"], at("(a"));
    assert!(method["value"].get("typeParameters").is_none());
    let comment = &method["typeParameters"]["params"][0]["leadingComments"][0]["value"];
    assert_eq!(comment, " c ");
    // An object's method keeps them in its function, which starts at its parameters too.
    let function = &body[1]["declarations"][0]["init"]["properties"][0]["value"];
    assert_eq!(function["start"], at("() {} }"));
    assert!(function["typeParameters"].is_object());
}

#[test]
fn a_part_counts_lines_from_where_its_parse_starts() {
    // A template part skips the terminators before it on its `\n` line.
    let json = syntax_tree("{a}\u{2028}{b + \u{2028}c}");
    assert!(json.contains(concat!(
        r#""name":"b","start":5,"end":6,"#,
        r#""loc":{"start":{"line":1,"column":5},"end":{"line":1,"column":6}}"#
    )));
    assert!(json.contains(concat!(
        r#""name":"c","start":10,"end":11,"#,
        r#""loc":{"start":{"line":2,"column":0},"end":{"line":2,"column":1}}"#
    )));
    // A script counts only the `\n` before it.
    let json = syntax_tree("\u{2028}<script>\nlet a;</script>");
    assert!(json.contains(
        r#""start":10,"end":16,"loc":{"start":{"line":2,"column":0},"end":{"line":2,"column":6}}"#
    ));
}

#[test]
fn an_each_expression_acorn_typescript_ends_counts_lines_from_its_read() {
    let json = syntax_tree("<script lang=\"ts\"></script>x\u{2028}{#each a || b as e}{/each}");
    assert!(
        json.contains(concat!(
            r#""start":36,"end":42,"#,
            r#""loc":{"start":{"line":1,"column":36},"end":{"line":1,"column":47}}"#
        )),
        "{json}"
    );
}

#[test]
fn the_parts_of_one_read_count_the_terminators_between_them() {
    for (source, b) in [("{@debug a,\u{2028}b}", 11), ("{ @debug a,\u{2028}b}", 12)] {
        let json = syntax_tree(source);
        let place = concat!(
            r#""loc":{"start":{"line":2,"column":0},"#,
            r#""end":{"line":2,"column":1}}"#
        );
        let b = format!(r#""name":"b","start":{b},"end":{},{place}"#, b + 1);
        assert!(json.contains(&b), "{json}");
    }
    // A snippet's parameters are one read and its body is another.
    let json = syntax_tree("{#snippet s(a,\u{2028}b)}{a}{/snippet}");
    assert!(json.contains(concat!(
        r#""name":"b","start":15,"end":16,"#,
        r#""loc":{"start":{"line":2,"column":0},"end":{"line":2,"column":1}}"#
    )));
    assert!(json.contains(concat!(
        r#""name":"a","start":19,"end":20,"#,
        r#""loc":{"start":{"line":1,"column":19},"end":{"line":1,"column":20}}"#
    )));
}

#[test]
fn a_textarea_decodes_its_text_as_an_attribute_value() {
    let json = syntax_tree("<textarea>&notit</textarea><p>&notit</p>");
    assert!(json.contains(r#""raw":"&notit","data":"&notit""#));
    assert!(json.contains(r#""raw":"&notit","data":"¬it""#));
}

#[test]
fn a_stylesheet_name_keeps_an_escape_that_is_not_hexadecimal() {
    let json = syntax_tree(r"<style>.b\+, .\31 0 { color: red }</style>");
    assert!(json.contains(r#""type":"ClassSelector","name":"b\\+""#));
    assert!(json.contains(r#""type":"ClassSelector","name":"10""#));
}

#[test]
fn a_pseudo_class_argument_is_the_selector_list_svelte_reads() {
    let json = syntax_tree("<style>p:nth-child(1) { color: red }</style>");
    assert!(json.contains(r#""selectors":[{"type":"Nth","value":"1","start":19,"end":20}]"#));
    let json = syntax_tree("<style>p:lang(en) { color: red }</style>");
    assert!(
        json.contains(r#""selectors":[{"type":"TypeSelector","name":"en","start":14,"end":16}]"#)
    );
    // An `of` takes the whitespace after it, and the selectors after it are in its compound.
    let json = syntax_tree("<style>p:nth-child(2n of .a) { color: red }</style>");
    assert!(json.contains(concat!(
        r#""selectors":[{"type":"Nth","value":"2n of ","start":19,"end":25},"#,
        r#"{"type":"ClassSelector","name":"a","start":25,"end":27}]"#
    )));
}

#[test]
fn a_custom_renderer_option_is_read_into_the_options() {
    let json = syntax_tree("<svelte:options customRenderer=\"x\" />");
    assert!(json.contains("\"customRenderer\":\"x\""), "{json}");
    let json = syntax_tree("<svelte:options customRenderer={null} />");
    assert!(json.contains("\"customRenderer\":null"), "{json}");
}

#[test]
fn the_options_hold_the_value_svelte_reads() {
    for (option, value) in [
        ("namespace={\"svg\"}", r#""namespace":"svg""#),
        (
            "namespace=\"http://www.w3.org/1998/Math/MathML\"",
            r#""namespace":"mathml""#,
        ),
        ("namespace=\"&#115;vg\"", r#""namespace":"svg""#),
        ("css={\"injected\"}", r#""css":"injected""#),
    ] {
        let json = syntax_tree(&format!("<svelte:options {option} />"));
        assert!(json.contains(value), "{option}: {json}");
    }
}

#[test]
fn a_type_in_parentheses_in_the_template_keeps_them() {
    for part in [
        "{a as (B)}",
        "{@const a: (B) = c}",
        "{#each a as b: (B) (b)}{/each}",
        "{#snippet s(a: /* c */ ( B )[])}{/snippet}",
        "<p a={b as (B)} />",
    ] {
        let json = syntax_tree(&format!("<script lang=\"ts\"></script>{part}"));
        assert!(json.contains("TSParenthesizedType"), "{part}: {json}");
    }
    let json = syntax_tree("<script lang=\"ts\"></script>{(a as B)}{f<B>(a)}");
    assert!(!json.contains("TSParenthesizedType"), "{json}");
}

#[test]
fn both_parsers_throw_what_acorn_throws_in_a_script() {
    for script in [
        "let a; let a;",
        "eval = 1;",
        "with (a) {}",
        "function f() { super.x }",
    ] {
        for loose in [false, true] {
            let source = format!("<p>é</p><script>{script}</script>");
            let error = parse(&source, loose).expect_err(script);
            assert_eq!(error.code, "js_parse_error", "{script}, loose: {loose}");
        }
    }
    // A script's error comes before the error of the sheet or the markup after it.
    for source in [
        "<script>delete x</script><style>a{</style>",
        "<script>delete x</script><p>{/if}",
    ] {
        let error = parse(source, false).expect_err(source);
        assert_eq!(error.code, "js_parse_error", "{source}");
    }
    // The loose parser goes on after an expression, but not after a snippet's parameters.
    parse("{delete x}", false).unwrap_err();
    parse("{delete x}", true).expect("parses loosely");
    parse("{#snippet a(b, b)}{/snippet}", true).unwrap_err();
    // Acorn sees a name declared twice in one tag, and not in two.
    parse("{let a, a}", false).unwrap_err();
    parse("{let a}{let a}", false).expect("parses");
    parse("{#if p}{ @const { a, a } = p}{/if}", false).expect("parses");
    // A `{@const}`'s pattern is not one the loose parser goes on after; its value is.
    parse("{#if p}{@const { a = (b, b) => 1 } = p}{/if}", true).unwrap_err();
    parse("{#if p}{@const a = (b, b) => 1}{/if}", true).expect("parses loosely");
    for value in ["super.x", "() => super.x", "super()"] {
        for loose in [false, true] {
            parse(&format!("{{#snippet s(x = {value})}}{{/snippet}}"), loose).unwrap_err();
        }
    }
}

#[test]
fn a_name_a_script_declares_twice_is_the_parse_error_loose_or_not() {
    for loose in [false, true] {
        let error = parse("<script>let a = 1; let a = 2;</script>", loose).expect_err("refuses");
        assert_eq!(error.code, "js_parse_error", "loose {loose}: {error:?}");
    }
}

#[test]
fn debug_identifiers_share_their_sequence_s_comments() {
    let json = syntax_tree("{@debug /* c */ a,b}");
    assert!(!json.contains("leadingComments"));
    let json = syntax_tree("{@debug a, b /* c */}");
    assert!(!json.contains("trailingComments"));
    let json = syntax_tree("{@debug a /* c */}");
    assert!(json.contains(r#""column":9}},"trailingComments":[{"type":"Block","value":" c ""#));
}

#[test]
fn a_comment_after_a_snippet_parameter_and_its_comma_trails_it() {
    let json = syntax_tree("{#snippet s(a, // c\n b)}{a}{/snippet}");
    assert!(json.contains(r#""column":13}},"trailingComments":[{"type":"Line","value":" c""#));
    assert!(!json.contains("leadingComments"));
}

/// From svelte 5.63.0's `parse`, which adds the type after acorn read the pattern.
#[test]
fn a_blocks_destructuring_pattern_ends_after_its_type_and_its_location_before_it() {
    let tree = |source: &str| -> serde_json::Value {
        serde_json::from_str(&syntax_tree(source)).expect("JSON")
    };
    let place = |node: &serde_json::Value| {
        let at = |key: &str| node[key].as_u64().expect("a position");
        (
            at("start"),
            at("end"),
            node["loc"]["end"]["column"].as_u64(),
        )
    };
    let each = tree("<script lang=\"ts\"></script>{#each a as { b } : T}{/each}");
    let pattern = &each["fragment"]["nodes"][0]["context"];
    assert_eq!(place(pattern), (39, 48, Some(44)));
    assert_eq!(place(&pattern["typeAnnotation"]), (44, 48, None));
    let constant = tree("<script lang=\"ts\"></script>{#if a}{@const [b]: T = c}{/if}");
    let tag = &constant["fragment"]["nodes"][0]["consequent"]["nodes"][0];
    let pattern = &tag["declaration"]["declarations"][0]["id"];
    assert_eq!(place(pattern), (42, 48, Some(45)));
    assert_eq!(place(&pattern["typeAnnotation"]), (45, 48, None));
}

/// Each comment of `source`'s tree with the side and the node it is attached to.
fn attachments(source: &str) -> String {
    fn walk(node: &serde_json::Value, found: &mut Vec<String>) {
        match node {
            serde_json::Value::Array(nodes) => nodes.iter().for_each(|node| walk(node, found)),
            serde_json::Value::Object(fields) => {
                for side in ["leading", "trailing"] {
                    let comments = node[format!("{side}Comments")].as_array();
                    for comment in comments.into_iter().flatten() {
                        let value = comment["value"].as_str().unwrap_or_default().trim();
                        let kind = node["type"].as_str().unwrap_or_default();
                        found.push(format!("{value} {side} {kind}@{}", node["start"]));
                    }
                }
                fields.values().for_each(|node| walk(node, found));
            }
            _ => {}
        }
    }
    let tree = serde_json::from_str(&syntax_tree(source)).expect("a tree");
    let mut found = Vec::new();
    walk(&tree, &mut found);
    found.sort();
    found.join(", ")
}

/// From svelte 5.63.0's `parse`.
#[test]
fn a_node_svelte_takes_out_after_the_walk_still_takes_its_comments() {
    let typed = "<script lang=\"ts\"></script>";
    for (source, attached) in [
        // An assertion or a sequence is dropped with them.
        (
            "{#each a || b /* c */ as e}x{/each}",
            "c trailing Identifier@39",
        ),
        ("{#each a || /* c */ b as e}x{/each}", ""),
        ("{#each /* c */ a as e}x{/each}", ""),
        ("{#each /* c */ a, i}x{/each}", ""),
    ] {
        assert_eq!(
            attachments(&format!("{typed}{source}")),
            attached,
            "{source}"
        );
    }
    for (source, attached) in [
        // Parentheses give them to their expression.
        ("{/* c */ (a)}", "c leading Identifier@10"),
        ("{(a) /* c */}", "c trailing Identifier@2"),
        ("{((a) /* c */)}", "c trailing Identifier@3"),
        ("{( /* c */ (a) )}", "c leading Identifier@12"),
        ("{( a /* c */ /* d */ )}", "c trailing Identifier@3"),
        (
            "{/* c */ (a, /* d */ b)}",
            "c leading SequenceExpression@10, d trailing Identifier@10",
        ),
        (
            "{f(/* c */ (a) /* d */)}",
            "c leading Identifier@12, d trailing Identifier@12",
        ),
        (
            "{#each a as e (/* c */ (k))}x{/each}",
            "c leading Identifier@24",
        ),
        ("{@debug /* c */ (a)}", "c leading Identifier@17"),
        ("{() => { if (/* c */ (a)) b; }}", "c leading Identifier@22"),
        ("<p q={/* c */ (a?.b)}></p>", "c leading ChainExpression@15"),
        ("{#each /* c */ a, i}x{/each}", ""),
    ] {
        assert_eq!(attachments(source), attached, "{source}");
    }
}

/// From svelte 5.63.0's `parse`.
#[test]
fn comments_follow_the_order_acorn_sets_the_fields_in() {
    for (source, attached) in [
        ("{`${/* c */ a}`}", "c leading Identifier@12"),
        ("{`x${a /* c */}y`}", "c trailing Identifier@5"),
        (
            "<script>switch (a) { case /* c */ 1: b; }</script>",
            "c leading ExpressionStatement@37",
        ),
        (
            "<script>$ /* c */ : a = b;</script>",
            "c leading ExpressionStatement@20",
        ),
        (
            r#"<script lang="ts">f /* c */ /* d */ <T>(a);</script>"#,
            "c trailing Identifier@18, d leading Identifier@40",
        ),
        (
            r#"<script lang="ts">x = < /* c */ T>(a): U => a;</script>"#,
            "c leading TSTypeAnnotation@37",
        ),
        (
            r#"<script lang="ts">x = async < /* c */ T>(a): U => a;</script>"#,
            "c leading TSTypeParameter@38",
        ),
    ] {
        assert_eq!(attachments(source), attached, "{source}");
    }
}

#[test]
fn a_comment_after_an_import_source_leaves_its_options_in_a_list() {
    let json = syntax_tree(r#"<script lang="ts"></script>{import("a" /* s */, {})}"#);
    assert!(json.contains(
        r#""trailingComments":[{"type":"Block","value":" s ","start":39,"end":46}]},"arguments":[{"#
    ));
}

#[test]
fn a_comment_after_a_type_parameters_name_is_before_its_constraint_or_default() {
    // acorn-typescript keeps the name as a string, which takes no comment.
    let comment = r#""leadingComments":[{"type":"Block","value":" c ""#;
    for (rest, key) in [("extends U", "constraint"), ("= U", "default")] {
        let json = syntax_tree(&format!(
            "<script lang=\"ts\">type X<T /* c */ {rest}> = V;</script>"
        ));
        let node = json.split(&format!(r#""{key}":"#)).nth(1).expect(key);
        assert!(node.contains(comment), "{rest}: {json}");
        assert_eq!(json.matches("Comments").count(), 1, "{rest}");
    }
}

#[test]
fn a_comment_beside_parentheses_around_a_type_is_theirs() {
    let json = syntax_tree(
        "<script lang=\"ts\">let a: A</* c */ (/* d */ (T /* e */) /* f */), U>;</script>",
    );
    let json = &json[json.find("\"instance\":{").expect("an instance")..];
    let types: Vec<_> = json.split("TSParenthesizedType").collect();
    let [_, outer, inner] = types[..] else {
        panic!("two pairs: {json}");
    };
    // Each pair writes its own comments after the type inside it.
    let place = |value: &str| json.find(&format!(r#""value":" {value} ""#)).expect(value);
    assert!(!outer.contains("Comments"));
    assert!(inner.contains("Comments"));
    assert!(place("e") < place("d") && place("d") < place("c"), "{json}");
}
