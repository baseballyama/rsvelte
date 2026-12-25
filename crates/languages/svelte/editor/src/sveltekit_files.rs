//! The route files of a `SvelteKit` project that an editor creates, with the text the official
//! Svelte extension writes in each.

/// A route file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RouteFile {
    Page,
    PageLoad,
    PageServerLoad,
    Layout,
    LayoutLoad,
    LayoutServerLoad,
    Server,
    Error,
}

/// What the text of a route file depends on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Project {
    pub language: Language,
    /// The major and minor version of its `SvelteKit`.
    pub kit: (u64, u64),
}

/// The language of a project's scripts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    JavaScript,
    TypeScript,
    /// TypeScript that reads `satisfies`, since 4.9.
    TypeScriptWithSatisfies,
}

impl Language {
    #[must_use]
    pub const fn is_typescript(self) -> bool {
        !matches!(self, Self::JavaScript)
    }
}

/// The `SvelteKit` that declares `PageProps` and `LayoutProps`.
const PROPS: (u64, u64) = (2, 16);
/// The `SvelteKit` that has `$app/state`.
const APP_STATE: (u64, u64) = (2, 12);

impl RouteFile {
    pub const ALL: [Self; 8] = [
        Self::Page,
        Self::PageLoad,
        Self::PageServerLoad,
        Self::Layout,
        Self::LayoutLoad,
        Self::LayoutServerLoad,
        Self::Server,
        Self::Error,
    ];

    /// The name an editor asks for it by.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Page => "page",
            Self::PageLoad => "pageLoad",
            Self::PageServerLoad => "pageServerLoad",
            Self::Layout => "layout",
            Self::LayoutLoad => "layoutLoad",
            Self::LayoutServerLoad => "layoutServerLoad",
            Self::Server => "server",
            Self::Error => "error",
        }
    }

    /// Its file name in a project that is TypeScript when `typescript`.
    #[must_use]
    pub fn file_name(self, typescript: bool) -> String {
        let script = if typescript { "ts" } else { "js" };
        match self {
            Self::Page => "+page.svelte".to_owned(),
            Self::PageLoad => format!("+page.{script}"),
            Self::PageServerLoad => format!("+page.server.{script}"),
            Self::Layout => "+layout.svelte".to_owned(),
            Self::LayoutLoad => format!("+layout.{script}"),
            Self::LayoutServerLoad => format!("+layout.server.{script}"),
            Self::Server => format!("+server.{script}"),
            Self::Error => "+error.svelte".to_owned(),
        }
    }

    /// The text the official extension writes in it in `project`, a runes project.
    #[must_use]
    pub const fn text(self, project: Project) -> &'static str {
        let typescript = project.language.is_typescript();
        let props =
            project.kit.0 > PROPS.0 || (project.kit.0 == PROPS.0 && project.kit.1 >= PROPS.1);
        let app_state = project.kit.0 > APP_STATE.0
            || (project.kit.0 == APP_STATE.0 && project.kit.1 >= APP_STATE.1);
        match self {
            Self::Page => match (typescript, props) {
                (true, true) => PAGE_TYPESCRIPT_PROPS,
                (true, false) => PAGE_TYPESCRIPT,
                (false, true) => PAGE_PROPS,
                (false, false) => PAGE,
            },
            Self::Layout => match (typescript, props) {
                (true, true) => LAYOUT_TYPESCRIPT_PROPS,
                (true, false) => LAYOUT_TYPESCRIPT,
                (false, true) => LAYOUT_PROPS,
                (false, false) => LAYOUT,
            },
            Self::Error => match (typescript, app_state) {
                (true, true) => ERROR_TYPESCRIPT_STATE,
                (true, false) => ERROR_TYPESCRIPT,
                (false, true) => ERROR_STATE,
                (false, false) => ERROR,
            },
            Self::PageLoad => load(LOADS[0], project.language),
            Self::PageServerLoad => load(LOADS[1], project.language),
            Self::LayoutLoad => load(LOADS[2], project.language),
            Self::LayoutServerLoad => load(LOADS[3], project.language),
            Self::Server => {
                if typescript {
                    SERVER_TYPESCRIPT
                } else {
                    SERVER
                }
            }
        }
    }
}

/// A load function's texts: in JavaScript, in TypeScript, and in TypeScript with `satisfies`.
type Load = [&'static str; 3];

const fn load(texts: Load, language: Language) -> &'static str {
    match language {
        Language::JavaScript => texts[0],
        Language::TypeScript => texts[1],
        Language::TypeScriptWithSatisfies => texts[2],
    }
}

const PAGE: &str = "<script>
    /** @type {{ data: import('./$types').PageData }} */
    let { data } = $props();
</script>";

const PAGE_PROPS: &str = "<script>
    /** @type {import('./$types').PageProps} */
    let { data } = $props();
</script>";

const PAGE_TYPESCRIPT: &str = "<script lang=\"ts\">
    import type { PageData } from './$types';

    let { data }: { data: PageData } = $props();
</script>";

const PAGE_TYPESCRIPT_PROPS: &str = "<script lang=\"ts\">
    import type { PageProps } from './$types';

    let { data }: PageProps = $props();
</script>";

const LAYOUT: &str = "<script>
    /** @type {{ data: import('./$types').LayoutData, children: import('svelte').Snippet }} */
    let { data, children } = $props();
</script>

{@render children()}";

const LAYOUT_PROPS: &str = "<script>
    /** @type {import('./$types').LayoutProps} */
    let { data, children } = $props();
</script>

{@render children()}";

const LAYOUT_TYPESCRIPT: &str = "<script lang=\"ts\">
    import type { Snippet } from 'svelte';
    import type { LayoutData } from './$types';

    let { data, children }: { data: LayoutData, children: Snippet } = $props();
</script>

{@render children()}";

const LAYOUT_TYPESCRIPT_PROPS: &str = "<script lang=\"ts\">
    import type { LayoutProps } from './$types';

    let { data, children }: LayoutProps = $props();
</script>

{@render children()}";

const ERROR: &str = "<script>
    import { page } from '$app/stores';
</script>

<h1>{$page.status}: {$page.error.message}</h1>";

const ERROR_STATE: &str = "<script>
    import { page } from '$app/state';
</script>

<h1>{page.status}: {page.error.message}</h1>";

const ERROR_TYPESCRIPT: &str = "<script lang=\"ts\">
    import { page } from '$app/stores';
</script>

<h1>{$page.status}: {$page.error?.message}</h1>";

const ERROR_TYPESCRIPT_STATE: &str = "<script lang=\"ts\">
    import { page } from '$app/state';
</script>

<h1>{page.status}: {page.error?.message}</h1>";

/// The load functions of a page, a page's server, a layout and a layout's server. The extension
/// ends a page's JavaScript load with `};` and a layout's with `}`.
const LOADS: [Load; 4] = [
    [
        "/** @type {import('./$types').PageLoad} */
export async function load() {
    return {};
};",
        "import type { PageLoad } from './$types';

export const load: PageLoad = async () => {
    return {};
};",
        "import type { PageLoad } from './$types';

export const load = (async () => {
    return {};
}) satisfies PageLoad;",
    ],
    [
        "/** @type {import('./$types').PageServerLoad} */
export async function load() {
    return {};
};",
        "import type { PageServerLoad } from './$types';

export const load: PageServerLoad = async () => {
    return {};
};",
        "import type { PageServerLoad } from './$types';

export const load = (async () => {
    return {};
}) satisfies PageServerLoad;",
    ],
    [
        "/** @type {import('./$types').LayoutLoad} */
export async function load() {
    return {};
}",
        "import type { LayoutLoad } from './$types';

export const load: LayoutLoad = async () => {
    return {};
};",
        "import type { LayoutLoad } from './$types';

export const load = (async () => {
    return {};
}) satisfies LayoutLoad;",
    ],
    [
        "/** @type {import('./$types').LayoutServerLoad} */
export async function load() {
    return {};
}",
        "import type { LayoutServerLoad } from './$types';

export const load: LayoutServerLoad = async () => {
    return {};
};",
        "import type { LayoutServerLoad } from './$types';

export const load = (async () => {
    return {};
}) satisfies LayoutServerLoad;",
    ],
];

const SERVER: &str = "/** @type {import('./$types').RequestHandler} */
export async function GET() {
    return new Response();
};";

const SERVER_TYPESCRIPT: &str = "import type { RequestHandler } from './$types';

export const GET: RequestHandler = async () => {
    return new Response();
};";

#[cfg(test)]
mod tests;
