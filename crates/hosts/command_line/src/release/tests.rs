use std::sync::Arc;

use rsvelte_kernel::computation::registry::Registry;

use super::*;

#[test]
fn the_installed_plugins_run_every_command_and_no_other_language() {
    let mut settings = rsvelte_plugin_interface::Settings::new(
        Selection::DocumentTasks,
        Arc::new(rsvelte_plugin_interface::NoFunctions),
    );
    let mut reg = Registry::new();
    rsvelte_plugin_interface::install(&mut reg, EXTENSIONS, &mut settings).unwrap();
    assert_eq!(reg.validate_plugins(), Ok(()));
    assert_eq!(reg.check_task_identifiers(TYPECHECK), Ok(()));
    let plugins: Vec<_> = reg.plugins().map(|plugin| plugin.identifier).collect();
    assert!(
        plugins.iter().all(|p| ["svelte.", "typescript.", "vue."]
            .iter()
            .any(|language| p.starts_with(language))),
        "{plugins:?}"
    );
}
