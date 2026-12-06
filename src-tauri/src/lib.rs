use std::sync::Mutex;

use sysinfo::System;

/// Held by every test that changes HOME or XDG_DATA_HOME: env vars are
/// process-wide and cargo runs tests in parallel threads, so an unguarded
/// pair of such tests reads each other's scratch dirs (flaky trash test).
#[cfg(test)]
pub(crate) static TEST_ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

mod pq_update;
mod accounts;
mod admin_history;
mod backup;
mod benchmark;
mod bluetooth;
mod boot_manager;
mod cache_size;
mod certificates;
mod crash_analyzer;
mod dependencies;
mod disk_image;
mod disk_tree;
mod disk_write;
mod disks;
mod dns_lookup;
mod docker;
mod drivers;
mod duplicates;
mod firewall;
mod gpu;
mod hardware;
mod hardware_details;
mod install_info;
mod ollama;
mod power_profiles;
mod reboot_required;
mod hardware_inventory;
mod privileged_inventory;
mod hosts_blocklist;
mod hwmon;
mod hashcheck;
mod largefiles;
mod logs;
mod malwarescan;
mod network;
mod network_write;
mod optimizations;
mod packages;
mod notifications;
mod orphan_configs;
mod perf_history;
mod peripherals;
mod ping;
mod pkexec_bootstrap;
mod portable_apps;
mod portscan;
mod processes;
mod report;
mod scripts;
mod secure_temp;
mod security_write;
mod sensors;
mod smart;
mod snapshots;
mod subprocess;
mod system;
mod system_tools;
mod terminal;
mod traceroute;
mod trash;
mod update_history;

/// Combines each detected native manager's `list_upgradable()` outcome
/// (already tagged with that manager's id) into one result. A host with two
/// native managers is rare but real (see `detect_package_managers`'s own
/// doc comment) -- if one of them fails, that must not discard updates
/// already found by another that succeeded, matching this codebase's
/// dominant "each source degrades independently" philosophy (`network.rs`,
/// `docker.rs`, ...) rather than the previous all-or-nothing `?` in a loop.
/// A manager's error is only surfaced (attributed, e.g. "apt: permission
/// denied") when EVERY manager failed and there is nothing else to show --
/// in the overwhelmingly common single-manager case this preserves the
/// original, still-useful behavior exactly.
fn aggregate_update_results(results: Vec<(&str, Result<Vec<packages::PackageUpdate>, String>)>) -> Result<Vec<packages::PackageUpdate>, String> {
    let mut all_updates = Vec::new();
    let mut first_error = None;
    for (manager_id, result) in results {
        match result {
            Ok(updates) => all_updates.extend(updates),
            Err(e) => {
                first_error.get_or_insert(format!("{manager_id}: {e}"));
            }
        }
    }
    if all_updates.is_empty() {
        if let Some(e) = first_error {
            return Err(e);
        }
    }
    Ok(all_updates)
}

/// Combines the native-manager aggregate outcome with the independent
/// Flatpak/Snap universal layer. Native and universal are genuinely
/// unrelated sources (`list_universal_updates()` already treats a failing
/// Flatpak/Snap as a silent, independent skip -- see its own doc comment),
/// so a native-side error must never hide universal updates that were
/// successfully found: previously `list_updates()` used `?` directly on
/// `aggregate_update_results`'s outcome, which propagated a native error
/// (e.g. every native manager failing due to a transient lock/network
/// issue) and returned Err WITHOUT EVER QUERYING Flatpak/Snap at all --
/// hiding real, independently-available updates behind a bare native-only
/// error message, contradicting this same file's own documented
/// "each source degrades independently" philosophy at the aggregation
/// layer directly above.
fn combine_native_and_universal(
    native: Result<Vec<packages::PackageUpdate>, String>,
    universal: Vec<packages::PackageUpdate>,
) -> Result<Vec<packages::PackageUpdate>, String> {
    match native {
        Ok(mut native_updates) => {
            native_updates.extend(universal);
            Ok(native_updates)
        }
        Err(native_error) if universal.is_empty() => Err(native_error),
        Err(_) => Ok(universal),
    }
}

#[tauri::command]
fn list_updates() -> Result<Vec<packages::PackageUpdate>, String> {
    let native_results: Vec<(&str, Result<Vec<packages::PackageUpdate>, String>)> = packages::detect_package_managers()
        .iter()
        .map(|manager| (manager.id(), manager.list_upgradable()))
        .collect();
    let native_outcome = aggregate_update_results(native_results);
    let universal_updates = packages::universal::list_universal_updates();
    combine_native_and_universal(native_outcome, universal_updates)
}

/// Returns the id of the first detected native package manager
/// ("apt"/"dnf"/"pacman"/"zypper"), or `None` if none is present. Thin
/// wrapper over the already-tested `packages::detect_package_managers()` —
/// no dedicated test here for the same reason `list_updates` has none:
/// it's a pure aggregation over an already-verified primitive, and actually
/// exercising manager detection requires the real host's binaries (already
/// covered by `detected_manager_id_matches_binary_name` in
/// `packages/mod.rs`).
#[tauri::command]
fn detect_native_manager() -> Option<String> {
    packages::detect_package_managers()
        .first()
        .map(|m| m.id().to_string())
}

/// Environment variables of the app's own process, i.e. exactly what the
/// invoking user's shell environment looked like when NiTruX was launched
/// -- a normal, expected diagnostic view of one's own environment, nothing
/// exposed that the user couldn't already see in their own shell.
#[tauri::command]
fn get_environment_variables() -> Vec<(String, String)> {
    std::env::vars().collect()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_process::init())
        // Held for the app's lifetime so CPU usage deltas can be computed
        // across repeated refreshes (see system::build_snapshot doc comment).
        .manage(Mutex::new(System::new_all()))
        .manage(terminal::TerminalState::default())
        .invoke_handler(tauri::generate_handler![
            crate::pq_update::update_verify_pq,
            system::get_system_snapshot,
            install_info::get_install_info,
            disk_image::list_whole_disks,
            disk_image::write_iso_to_usb,
            disk_image::restore_disk_image,
            admin_history::get_admin_history,
            reboot_required::get_reboot_required,
            ollama::ollama_status,
            ollama::ollama_chat,
            power_profiles::get_power_profiles,
            power_profiles::set_power_profile,
            accounts::get_user_accounts,
            sensors::get_sensor_snapshot,
            gpu::get_gpu_snapshot,
            hardware::get_pci_devices,
            hardware_details::get_hardware_details,
            drivers::get_driver_snapshot,
            logs::get_recent_logs,
            crash_analyzer::get_crash_events,
            list_updates,
            detect_native_manager,
            get_environment_variables,
            packages::list_installed_packages,
            perf_history::get_perf_history,
            perf_history::record_perf_sample,
            perf_history::clear_perf_history,
            peripherals::get_monitors,
            peripherals::get_usb_devices,
            peripherals::get_audio_sinks,
            peripherals::get_printers,
            peripherals::set_default_printer,
            packages::flatpak::install_flatpak_package,
            report::generate_system_report,
            report::generate_pdf_report,
            report::list_reports,
            report::save_text_report,
            report::save_pdf_report,
            report::delete_report,
            report::read_report,
            certificates::get_certificates,
            benchmark::run_benchmark,
            disks::list_disks,
            disks::list_disk_usage,
            disk_tree::get_directory_breakdown,
            duplicates::find_duplicate_files,
            largefiles::find_large_files_cmd,
            hashcheck::compute_file_hash,
            hashcheck::verify_file_hash,
            smart::get_smart_status,
            network::get_network_snapshot,
            network::get_network_interfaces,
            portscan::scan_ports_cmd,
            ping::ping_host,
            dns_lookup::dns_lookup,
            traceroute::traceroute_host,
            processes::get_processes,
            processes::get_systemd_services,
            processes::get_autostart_entries,
            processes::get_scheduled_tasks,
            docker::get_docker_snapshot,
            docker::docker_container_action,
            docker::docker_container_logs,
            docker::docker_image_remove,
            firewall::get_firewall_status,
            firewall::get_firewall_rules_privileged,
            firewall::set_firewall_enabled,
            hwmon::get_all_sensors,
            hardware_inventory::get_hardware_inventory,
            privileged_inventory::get_memory_modules,
            privileged_inventory::get_firmware_windows_key,
            privileged_inventory::get_smart_report,
            privileged_inventory::run_security_audit,
            malwarescan::scan_for_malware,
            snapshots::list_snapshots,
            snapshots::get_snapshot_backend,
            snapshots::restore_snapshot_file,
            packages::install::install_package,
            packages::install::uninstall_package,
            packages::install::upgrade_all_packages,
            packages::install::install_snap_package,
            network_write::write_hosts_file,
            hosts_blocklist::download_hosts_blocklist,
            network_write::set_dns_servers,
            network_write::add_firewall_rule,
            packages::store::get_install_sources,
            packages::store::search_packages,
            packages::store::setup_flatpak,
            packages::store::setup_snap,
            network_write::remove_firewall_rule,
            security_write::run_troubleshoot_action,
            security_write::create_snapshot,
            security_write::delete_snapshot,
            security_write::quarantine_file,
            disk_write::format_partition,
            disk_write::extend_partition,
            disk_write::clone_disk,
            disk_write::create_partition,
            disk_write::delete_partition,
            disk_write::shrink_partition,
            optimizations::get_optimization_snapshot,
            cache_size::get_cache_size_report,
            dependencies::scan_missing_dependencies,
            dependencies::check_required_tools,
            backup::create_backup,
            backup::list_backups,
            bluetooth::get_bluetooth_status,
            bluetooth::set_bluetooth_power,
            boot_manager::get_boot_manager_snapshot,
            boot_manager::get_grub_entries,
            boot_manager::set_grub_timeout,
            boot_manager::set_grub_default,
            boot_manager::grub_reboot_once,
            boot_manager::set_efi_boot_order,
            scripts::run_script,
            scripts::run_script_as_admin,
            trash::list_trash,
            trash::restore_trash_item,
            trash::delete_trash_item_permanently,
            trash::move_to_trash,
            orphan_configs::list_orphan_configs,
            notifications::send_desktop_notification,
            processes::set_autostart_entry_enabled,
            update_history::get_update_history,
            system_tools::run_system_tool,
            terminal::spawn_terminal,
            terminal::write_to_terminal,
            terminal::resize_terminal,
            terminal::close_terminal,
            pkexec_bootstrap::is_pkexec_integration_installed,
            pkexec_bootstrap::install_pkexec_integration,
            portable_apps::list_portable_apps,
            portable_apps::download_portable_app,
            portable_apps::launch_portable_app,
            portable_apps::remove_portable_app,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::*;
    use packages::PackageUpdate;

    fn update(name: &str) -> PackageUpdate {
        PackageUpdate { name: name.to_string(), current_version: "1.0".to_string(), new_version: "1.1".to_string(), source: "apt".to_string() }
    }

    #[test]
    fn a_single_failing_manager_surfaces_its_attributed_error() {
        let result = aggregate_update_results(vec![("apt", Err("permission denied".to_string()))]);
        assert_eq!(result, Err("apt: permission denied".to_string()));
    }

    #[test]
    fn one_manager_failing_does_not_discard_another_managers_successful_updates() {
        // The bug this guards against: a naive `?` inside the aggregation
        // loop would propagate dnf's error and discard apt's already-found
        // updates entirely, even though apt succeeded.
        let result = aggregate_update_results(vec![
            ("apt", Ok(vec![update("curl")])),
            ("dnf", Err("dnf not configured".to_string())),
        ]);
        let updates = result.expect("should still return apt's updates despite dnf failing");
        assert_eq!(updates.len(), 1);
        assert_eq!(updates[0].name, "curl");
    }

    #[test]
    fn all_managers_failing_surfaces_the_first_error() {
        let result = aggregate_update_results(vec![
            ("apt", Err("first failure".to_string())),
            ("dnf", Err("second failure".to_string())),
        ]);
        assert_eq!(result, Err("apt: first failure".to_string()));
    }

    #[test]
    fn no_managers_detected_returns_an_empty_list_not_an_error() {
        let result = aggregate_update_results(vec![]);
        assert_eq!(result, Ok(vec![]));
    }

    fn flatpak_update(name: &str) -> PackageUpdate {
        PackageUpdate { name: name.to_string(), current_version: String::new(), new_version: "2.0".to_string(), source: "flatpak".to_string() }
    }

    #[test]
    fn combine_native_and_universal_appends_universal_to_a_successful_native_result() {
        let result = combine_native_and_universal(Ok(vec![update("curl")]), vec![flatpak_update("org.mozilla.firefox")]);
        let updates = result.expect("should succeed");
        assert_eq!(updates.len(), 2);
        assert_eq!(updates[0].name, "curl");
        assert_eq!(updates[1].name, "org.mozilla.firefox");
    }

    #[test]
    fn combine_native_and_universal_returns_universal_updates_even_when_native_fails() {
        // Regression guard for the actual bug: list_updates() used to `?`
        // straight through aggregate_update_results's outcome, discarding
        // Flatpak/Snap updates entirely -- and never even querying them --
        // whenever every native manager failed (a transient apt lock,
        // network error, etc.), even though Flatpak/Snap are a completely
        // independent source that had genuinely succeeded.
        let result = combine_native_and_universal(Err("apt: permission denied".to_string()), vec![flatpak_update("org.mozilla.firefox")]);
        let updates = result.expect("a native failure must not hide successfully-found universal updates");
        assert_eq!(updates.len(), 1);
        assert_eq!(updates[0].name, "org.mozilla.firefox");
    }

    #[test]
    fn combine_native_and_universal_surfaces_the_native_error_only_when_universal_is_also_empty() {
        // Preserves the original, still-useful single-source-of-truth error
        // message for the overwhelmingly common case: no Flatpak/Snap
        // updates at all (or those aren't installed), so the native error is
        // the only real information left to show.
        let result = combine_native_and_universal(Err("apt: permission denied".to_string()), vec![]);
        assert_eq!(result, Err("apt: permission denied".to_string()));
    }
}
