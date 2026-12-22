// Copyright © 2026 INGODSTUDIO. SPDX-License-Identifier: BUSL-1.1. See LICENSE for the Additional Use Grant.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod agent_ops;
mod basalt;
mod basalt_install;
mod brain;
mod cast_voice;
mod casting;
mod character_voice;
mod cli;
mod clip_cost;
mod commands;
mod control_maps;
mod covers;
mod deletion;
mod places;
mod storage;
mod layout_move;
mod deliveries;
mod desktop;
mod episode_draft;
mod godo;
mod gpt_image;
mod hardware;
mod install_extras;
mod loaded;
mod model_fetch;
mod model_catalog;
mod model_intake;
mod series;
mod model_layout;
mod models;
mod notebook;
mod picture_tags;
mod review;
mod setup;
mod skills;
mod smart_audit;
mod sound_library;
mod speech;
mod story;
mod studio;
mod first_run;
mod runtime_setup;
mod uninstall;
mod update;
mod visual_qc;
mod wardrobe;
mod worker;

use desktop::Desktop;
use tauri::Manager;

fn main() {
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    match arguments.as_slice() {
        [flag, request @ ..] if flag == "--cli" || (flag == "--headless" && request.is_empty()) => {
            if let Err(error) = cli::run(flag == "--headless", request) {
                eprintln!("Error: {error:#}");
                std::process::exit(if error.is::<desktop::QueueBusy>() {
                    3
                } else {
                    1
                });
            }
            return;
        }
        [flag] if flag == "--setup-runtime" => {
            // Run by the installer after it copies the program (see installer-hooks.nsh).
            if let Err(error) = runtime_setup::run() {
                println!("{error:#}");
                std::process::exit(1);
            }
            return;
        }
        [flag, scope] if flag == "--uninstall" => {
            // The uninstaller asks which data goes with the program (see installer-hooks.nsh).
            let result = scope.to_str().ok_or_else(|| anyhow::anyhow!("scope")).and_then(uninstall::Scope::parse).and_then(uninstall::run);
            if let Err(error) = result {
                eprintln!("{error:#}");
                std::process::exit(1);
            }
            return;
        }
        [flag] if flag == "--help" || flag == "-h" => {
            println!(
                "INGODVDO\nUsage: ingodvdo.exe [--cli [OPERATION [FIELD=VALUE ...] | REQUEST.json] | --headless | --version]\nStart with: ingodvdo.exe --cli setup\n--cli runs one operation by name, one JSON request from a file, or one from stdin. --headless processes all ready jobs at INGODVDO_DATA.\nhttps://github.com/InTechWeTrust/INGODVDO-BY-INGODSTUDIO/blob/main/docs/CLI.md"
            );
            return;
        }
        [flag] if flag == "--version" => {
            println!("INGODVDO {}", env!("CARGO_PKG_VERSION"));
            return;
        }
        [] => {}
        _ => {
            eprintln!("Unknown CLI arguments. Run ingodvdo.exe --help.");
            std::process::exit(2);
        }
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            let desktop = Desktop::open(desktop::data_root()?)?;
            app.asset_protocol_scope()
                .allow_directory(desktop.root.join("runs"), true)?;
            app.asset_protocol_scope()
                .allow_directory(desktop.root.join("assets"), true)?;
            app.asset_protocol_scope()
                .allow_directory(desktop.root.join("exports"), true)?;
            app.asset_protocol_scope()
                .allow_directory(desktop.root.join("voices"), true)?;
            // The people-facing folders: projects, standalone studio and the sound library.
            for root in desktop.media_roots() {
                app.asset_protocol_scope().allow_directory(root, true)?;
            }
            // WebView2 keeps its cache in the program's temp folder, not in the user profile.
            let webview = desktop.temp.join("webview");
            std::fs::create_dir_all(&webview)?;
            let window = app
                .config()
                .app
                .windows
                .first()
                .cloned()
                .ok_or("Missing main window config")?;
            tauri::WebviewWindowBuilder::from_config(app.handle(), &window)?
                .data_directory(webview)
                .build()?;
            worker::start(desktop.clone());
            skills::first_start(desktop.clone());
            desktop.write_agent_files();
            app.manage(desktop);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            godo::godo_chats,
            godo::godo_instructions,
            godo::godo_save_instructions,
            godo::godo_brain,
            godo::godo_set_brain,
            godo::godo_open,
            godo::godo_new,
            godo::godo_delete,
            godo::godo_say,
            godo::godo_answer,
            godo::godo_stop,
            skills::skills,
            skills::install_skill,
            skills::uninstall_skill,
            skills::install_default_skills,
            brain::subscription_login,
            brain::subscription_logout,
            brain::codex_scan,
            brain::codex_account,
            brain::codex_models,
            brain::codex_connect,
            brain::codex_connect_cancel,
            brain::codex_open_sign_in,
            clip_cost::clip_cost,
            model_catalog::model_catalog,
            model_catalog::reveal_model,
            model_catalog::release_standby,
            model_catalog::clear_memory,
            brain::subscription_status,
            brain::brain_plan,
            casting::cast_plan,
            casting::queue_cast,
            casting::import_guide_url,
            wardrobe::character_sheets,
            wardrobe::queue_character_sheet,
            wardrobe::save_character_sheet,
            wardrobe::scene_wardrobe,
            wardrobe::preview_wardrobe,
            wardrobe::set_scene_wardrobe,
            story::offline_episode,
            story::propose_shot_edits,
            story::apply_shot_edits,
            speech::production::sound_project,
            speech::production::dialogue_batch,
            speech::production::separate_stems,
            speech::production::check_dialogue,
            review::export_review,
            review::retime_take,
            control_maps::create_control_map,
            character_voice::character_voices,
            character_voice::assign_character_voice,
            character_voice::speak_character,
            visual_qc::inspect_take,
            commands::board,
            commands::runtime_status,
            commands::get_settings,
            commands::save_settings,
            commands::set_model_standby,
            commands::plan_render,
            commands::doctor,
            commands::create_series,
            commands::create_film,
            series::story_templates,
            commands::update_film,
            commands::create_workspace,
            commands::add_episode,
            covers::set_cover,
            deletion::delete_project_item,
            commands::series_aspect,
            commands::move_episode,
            commands::add_scene,
            commands::rename_scene,
            commands::add_shot,
            commands::rename_shot,
            commands::save_shot,
            commands::scene_visibility,
            commands::move_scene,
            commands::episode_automation,
            commands::enqueue,
            commands::enqueue_episode,
            commands::enqueue_batch,
            commands::enqueue_derived,
            commands::cancel_job,
            commands::rename_film,
            commands::dismiss_failed_jobs,
            commands::retry_job,
            commands::review,
            commands::select_take,
            commands::assets,
            commands::import_asset,
            commands::update_asset,
            commands::promote_asset,
            commands::director_draft,
            episode_draft::draft_film_episode,
            commands::import_episode,
            commands::export_episode,
            commands::export_timeline,
            commands::save_timeline,
            commands::load_timeline,
            commands::timeline_source,
            update::check_app_update,
            update::install_app_update,
            models::scan_model_library,
            models::download_model_file,
            models::remove_model_file,
            models::stop_model_download,
            sound_library::sound_shelf,
            model_layout::sound_models,
            notebook::continuity_book,
            gpt_image::gpt_image_ready,
            gpt_image::gpt_image,
            covers::generate_cover,
            commands::set_hard_cut,
            commands::set_join,
            commands::move_shot,
            gpt_image::gpt_character_sheet,
            gpt_image::set_sheet_model,
            gpt_image::image_models,
            notebook::continuity_build,
            model_layout::sound_model_adopt,
            model_layout::models_tidy,
            sound_library::sound_counts,
            sound_library::sound_bind,
            sound_library::sound_unbind,
            sound_library::sound_reveal,
            speech::speech_transcribe,
            speech::voice_masters,
            speech::voice_outputs,
            speech::rename_voice_master,
            speech::rename_voice_output,
            speech::delete_voice_output,
            speech::delete_voice_master,
            speech::voice_create_master,
            speech::voice_clone,
            studio::pick_paths,
            studio::list_models,
            studio::import_picked_media,
            studio::studio_recent,
            studio::studio_import_take,
            studio::studio_submit,
            studio::save_take_copy,
            studio::save_render_settings,
            studio::studio_presets,
            studio::save_studio_preset,
            studio::delete_studio_preset,
            studio::read_subtitles,
            studio::read_render_file,
            studio::render_log,
            studio::reveal_results,
            storage::reveal_folder,
            storage::project_storage,
            storage::item_size,
            first_run::setup_runtimes,
            storage::clean_unused_takes,
            storage::temp_storage,
            storage::clean_temp,
            studio::studio_prompt,
            studio::prepare_mask_canvas,
            studio::save_painted_mask,
            studio::create_refmod,
            studio::quantize_model,
            studio::free_tela_vram,
            studio::open_tela_releases
        ])
        .run(tauri::generate_context!())
        .expect("INGODVDO desktop failed");
}
