use rsvelte_kernel::computation::database::DocumentContext;
use rsvelte_kernel::computation::registry::Registry;
use rsvelte_kernel::diagnostics::Severity;
use rsvelte_kernel::source::document::Document;

/// The lines `svelte/no-navigation-without-resolve` reports in a page of a Kit 2 project whose
/// script imports `resolve` and declares `declarations`, then has `template`.
fn reported_lines(declarations: &str, template: &str) -> Vec<usize> {
    let source_text = format!(
        "<script lang=\"ts\">\n\timport {{ resolve }} from '$app/paths';\n{declarations}\n\
         </script>\n{template}\n"
    );
    let mut registry = Registry::new();
    crate::register(&mut registry);
    crate::project::register_without_files(&mut registry);
    let document = Document::new("Page.svelte".to_owned(), source_text.clone()).expect("source");
    let context = DocumentContext::new(&document, registry.artifacts());
    let mut configuration = crate::Configuration::new(crate::LintSettings::default());
    configuration
        .rule(
            "svelte/no-navigation-without-resolve",
            Severity::Error,
            &[],
            &[],
        )
        .expect("a known rule");
    let findings = crate::lint(&context, &configuration).expect("source parses");
    findings
        .iter()
        .map(|f| {
            source_text[..f.diagnostic.span.start_offset as usize]
                .lines()
                .count()
        })
        .collect()
}

const NONE: [usize; 0] = [];

/// typescript-eslint gives these `href`s the type `ResolvedPathname`, which upstream accepts with
/// type information; the rule reads the values instead.
#[test]
fn an_href_an_each_item_takes_from_resolve_is_accepted() {
    let links = "\tconst links = [{ href: resolve('/'), name: 'Home' }];";
    let template = concat!(
        "{#each links as { href, name } (href)}\n\t<a {href}>{name}</a>\n{/each}\n",
        "{#each links as link (link.href)}\n\t<a href={link.href}>{link.name}</a>\n{/each}",
    );
    assert_eq!(reported_lines(links, template), NONE);
    let nav = concat!(
        "\tconst home = resolve('/');\n",
        "\tconst nav = { home, groups: [{ links: [{ href: home }] }] };",
    );
    let template = concat!(
        "<a href={nav.home}>x</a>\n",
        "{#each nav.groups as group}{#each group.links as { href }}",
        "<a {href}>x</a>{/each}{/each}",
    );
    assert_eq!(reported_lines(nav, template), NONE);
    let through = "\tconst nav = { links: [{ href: resolve('/') }] };\n\tconst links = nav.links;";
    let template = "{#each links as link}<a href={link.href}>x</a>{/each}";
    assert_eq!(reported_lines(through, template), NONE);
    // A `let` nothing writes holds what it starts with.
    let written_once = "\tlet links = [{ href: resolve('/') }];";
    assert_eq!(reported_lines(written_once, template), NONE);
}

#[test]
fn an_href_whose_values_are_not_all_known_to_come_from_resolve_is_reported() {
    let template = "{#each links as link}<a href={link.href}>x</a>{/each}";
    for declarations in [
        "\tconst links = [{ href: resolve('/') }, { href: '/x' }];",
        "\tconst links = [{ href: resolve('/') }, { name: 'x' }];",
        "\tconst links = [{ href: resolve('/') }, ...more];",
        "\tconst links = makeLinks();",
        "\tlet links = [{ href: resolve('/') }];\n\tlinks = [];",
        "\tconst links = [{ href: resolve('/') }];\n\tlinks.push({ href: '/x' });",
        "\tconst links = [{ href: resolve('/') }];\n\tlinks[0].href = '/x';",
        "\tconst links = [{ href: resolve('/') }];\n\tchange(links);",
        "\tconst nav = { links: [{ href: resolve('/') }] };\n\tconst links = nav.links;\n\
         \tnav.links.push({ href: '/x' });",
    ] {
        let lines = reported_lines(declarations, template);
        assert_eq!(lines.len(), 1, "{declarations}: {lines:?}");
    }
    let links = "\tconst links = [{ href: resolve('/') }];";
    // A default value can be what the link gets.
    let template = "{#each links as { href = '/x' }}<a {href}>x</a>{/each}";
    assert_eq!(reported_lines(links, template), [5]);
    // The template changes the item.
    let template = concat!(
        "{#each links as link}",
        "<a href={link.href} onclick={() => (link.href = '/x')}>x</a>{/each}",
    );
    assert_eq!(reported_lines(links, template), [5]);
}

#[test]
fn a_rune_keeps_the_values_it_is_given() {
    let template = "{#each nav.links as link}<a href={link.href}>x</a>{/each}";
    let nav = "\tconst nav = { teams: [{ name: 'x' }], links: [{ href: resolve('/') }] };\n";
    for rune in ["$state", "$state.raw", "$derived"] {
        let declarations = format!("{nav}\tlet team = {rune}(nav.teams[0]);");
        assert_eq!(reported_lines(&declarations, template), NONE, "{rune}");
    }
    let shadowed = format!("\timport {{ $state }} from './change';\n{nav}\t$state(nav);");
    assert_eq!(reported_lines(&shadowed, template), [7]);
}

#[test]
fn a_rendered_snippet_changes_nothing_in_the_object_that_holds_it() {
    let links = "\tconst links = [{ href: resolve('/'), icon }];";
    for (tag, lines) in [
        ("{@render link.icon()}", NONE.to_vec()),
        ("{@render link.icon?.()}", NONE.to_vec()),
        ("{@render show(link)}", vec![5]),
        ("{link.icon()}", vec![5]),
    ] {
        let template = format!("{{#each links as link}}<a href={{link.href}}>{tag}</a>{{/each}}");
        assert_eq!(reported_lines(links, &template), lines, "{tag}");
    }
}

/// What upstream reports without type information stays reported.
#[test]
fn hrefs_without_resolve_are_reported() {
    let declarations = "\tconst links = [{ href: '/about', name: 'Home' }];\n\tconst h = '/x';";
    let template = concat!(
        "<a href={h}>x</a>\n<a href=\"/y\">y</a>\n",
        "{#each links as link (link.href)}\n\t<a href={link.href}>{link.name}</a>\n{/each}",
    );
    assert_eq!(reported_lines(declarations, template), [6, 7, 9]);
}

/// An absolute, fragment or empty literal is accepted through an item or a member as it is
/// written.
#[test]
fn a_literal_url_reached_through_an_item_or_a_member_is_accepted() {
    let declarations = concat!(
        "\tconst links = [{ href: 'https://example.com' }];\n",
        "\tconst mixed = [{ href: resolve('/') }, { href: 'https://example.com' }];\n",
        "\tconst frag = [{ href: resolve('/') }, { href: '#top' }];\n",
        "\tconst nav = { home: 'https://example.com', top: '#top' };",
    );
    let template = concat!(
        "{#each links as link}<a href={link.href}>x</a>{/each}\n",
        "{#each mixed as link}<a href={link.href}>x</a>{/each}\n",
        "{#each frag as { href }}<a {href}>x</a>{/each}\n",
        "<a href={nav.home}>x</a>\n<a href={nav.top}>x</a>",
    );
    assert_eq!(reported_lines(declarations, template), NONE);
    let declarations = concat!(
        "\timport { pushState } from '$app/navigation';\n",
        "\tconst nav = { p: '' };\n\tconst p = nav.p;\n\tpushState(p, {});",
    );
    assert_eq!(reported_lines(declarations, ""), NONE);
}

#[test]
fn elements_and_properties_are_read_through_indexes_spreads_and_computed_keys() {
    let declarations = concat!(
        "\tconst key = 'url';\n",
        "\tconst front = [resolve('/a')];\n",
        "\tconst paths = [...front, resolve('/b'), '/c'];\n",
        "\tconst o = { url: '/x', ...{ [key]: resolve('/d') }, 0: resolve('/e') };\n",
        "\tconst pairs = [['/x', resolve('/f')]];",
    );
    let template = concat!(
        "<a href={paths[0]}>x</a>\n<a href={paths[1]}>x</a>\n<a href={paths[2]}>x</a>\n",
        "<a href={o[key]}>x</a>\n<a href={o[0]}>x</a>\n",
        "{#each pairs as [, href]}<a {href}>x</a>{/each}\n",
        "{#each pairs as [href]}<a {href}>x</a>{/each}\n",
        "{#each [...front, ...more] as href}<a {href}>x</a>{/each}",
    );
    assert_eq!(reported_lines(declarations, template), [11, 15, 16]);
}

/// A value reached twice in one URL is no cycle, and a value that holds itself ends.
#[test]
fn values_that_refer_to_themselves_end() {
    let declarations = concat!(
        "\tconst home = resolve('/');\n\tconst paths = [home];\n",
        "\tconst a = { x: a.x };\n\tconst b = { ...b.y };",
    );
    let template = concat!(
        "<a href={Math.random() ? paths[0] : paths[0]}>x</a>\n",
        "<a href={a.x}>x</a>\n<a href={b.y}>x</a>",
    );
    assert_eq!(reported_lines(declarations, template), [9, 10]);
}

/// A navigation reads what it is given, so passing an element to one keeps the array known.
#[test]
fn an_element_given_to_a_navigation_keeps_its_array_known() {
    let declarations = concat!(
        "\timport { goto } from '$app/navigation';\n",
        "\tconst paths = [resolve('/')];\n\tgoto(paths[0]);\n",
        "\tconst other = [resolve('/')];\n\tgoto(other[0]);\n\tchange(other[0]);",
    );
    assert_eq!(reported_lines(declarations, ""), [7]);
}

/// typescript-eslint types these `href`s `ResolvedPathname | null`, which upstream accepts.
#[test]
fn a_nullish_item_beside_resolve_is_accepted() {
    let declarations = "\tconst links = [{ href: resolve('/') }, { href: null }];";
    let template = "{#each links as link}<a href={link.href}>x</a>{/each}";
    assert_eq!(reported_lines(declarations, template), NONE);
}

/// typescript-eslint gives each of these `ResolvedPathname` through what the file declares.
#[test]
fn a_value_declared_resolved_pathname_is_accepted() {
    let declarations = concat!(
        "\timport type { ResolvedPathname as Resolved } from '$app/types';\n",
        "\timport { goto } from '$app/navigation';\n",
        "\ttype Href = Resolved;\n",
        "\tinterface Link { href: Href; label: string }\n",
        "\tfunction home(): Resolved { return resolve('/'); }\n",
        "\tconst settings = (): Href => resolve('/settings');\n",
        "\tconst link: Link = { href: resolve('/'), label: 'Home' };\n",
        "\tconst first = home();\n",
        "\tgoto(first);\n",
        "\tgoto(settings());\n",
        "\tgoto(link.href);\n",
        "\tgoto('/x' as Resolved);",
    );
    assert_eq!(
        reported_lines(declarations, "<a href={link.href}>x</a>"),
        NONE
    );
}

/// typescript-eslint's type of each reported value is not `ResolvedPathname` alone. An index
/// signature beside a property does not change the property's type, nor does extending the
/// interface that declares it.
#[test]
fn a_value_declared_otherwise_is_reported() {
    let declarations = concat!(
        "\timport type { ResolvedPathname, Pathname } from '$app/types';\n",
        "\timport { goto } from '$app/navigation';\n",
        "\tinterface Open { href: ResolvedPathname; [key: string]: string }\n",
        "\tinterface Wide extends Open { label: string }\n",
        "\tfunction maybe(): ResolvedPathname | undefined { return undefined; }\n",
        "\tfunction plain(): Pathname { return '/'; }\n",
        "\tfunction later(open: Open, wide: Wide, optional?: ResolvedPathname) {\n",
        "\t\tgoto(open.href);\n",
        "\t\tgoto(wide.href);\n",
        "\t\tgoto(optional);\n",
        "\t}\n",
        "\tgoto(maybe());\n",
        "\tgoto(plain());",
    );
    assert_eq!(
        reported_lines(declarations, "<a href={maybe()}>x</a>"),
        [12, 14, 15]
    );
}
