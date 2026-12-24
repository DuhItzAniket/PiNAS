use super::format_bytes;
use crate::icons::{Ico, Icon};
use crate::ipc;
use crate::pages::error_banner;
use leptos::prelude::*;
use leptos::task::spawn_local;
use pinas_protocol::{DeviceId, ErrorInfo, FileEntry};
use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ListArgs {
    device_id: DeviceId,
    path: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PathArgs {
    device_id: DeviceId,
    path: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RenameArgs {
    device_id: DeviceId,
    old_path: String,
    new_path: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DeleteArgs {
    device_id: DeviceId,
    path: String,
    is_dir: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WriteTextArgs {
    device_id: DeviceId,
    path: String,
    content: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DownloadArgs {
    device_id: DeviceId,
    remote_path: String,
    local_path: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct UploadArgs {
    device_id: DeviceId,
    local_path: String,
    remote_path: String,
}

fn parent_dir(path: &str) -> String {
    let trimmed = path.trim_end_matches('/');
    if trimmed.is_empty() || trimmed == "/" || trimmed == "." {
        return "/".to_owned();
    }
    match trimmed.rsplit_once('/') {
        Some(("", _)) => "/".to_owned(),
        Some((p, _)) => p.to_owned(),
        None => ".".to_owned(),
    }
}

fn join_path(dir: &str, name: &str) -> String {
    if dir == "/" {
        format!("/{name}")
    } else if dir == "." {
        name.to_owned()
    } else {
        format!("{}/{name}", dir.trim_end_matches('/'))
    }
}

#[component]
pub fn FilesTab(device_id: DeviceId, default_home: String) -> impl IntoView {
    let current_dir = RwSignal::new(default_home);
    let path_input = RwSignal::new(current_dir.get_untracked());
    let entries: RwSignal<Option<Result<Vec<FileEntry>, ErrorInfo>>> = RwSignal::new(None);
    let status_msg: RwSignal<Option<String>> = RwSignal::new(None);
    let action_err: RwSignal<Option<ErrorInfo>> = RwSignal::new(None);

    // Inline dialogs
    let new_dir_name = RwSignal::new(String::new());
    let editing: RwSignal<Option<(String, String)>> = RwSignal::new(None);
    let confirm_del: RwSignal<Option<FileEntry>> = RwSignal::new(None);
    let rename_target: RwSignal<Option<(String, String)>> = RwSignal::new(None);
    let local_upload_path = RwSignal::new(String::new());
    let local_download_dir = RwSignal::new(String::new());

    let load_dir = move |path: String| {
        current_dir.set(path.clone());
        path_input.set(path.clone());
        entries.set(None);
        action_err.set(None);
        spawn_local(async move {
            let res: Result<Vec<FileEntry>, ErrorInfo> =
                ipc::invoke("files_list", &ListArgs { device_id, path }).await;
            entries.set(Some(res));
        });
    };

    load_dir(current_dir.get_untracked());

    let open_editor = move |path: String| {
        action_err.set(None);
        spawn_local(async move {
            match ipc::invoke::<_, String>("files_read_text", &PathArgs { device_id, path: path.clone() })
                .await
            {
                Ok(text) => editing.set(Some((path, text))),
                Err(e) => action_err.set(Some(e)),
            }
        });
    };

    view! {
        <div class="stack">
            <div class="card stack">
                <div class="row">
                    <button class="btn ghost key-btn" on:click=move |_| load_dir(parent_dir(&current_dir.get()))>"↑ Up"</button>
                    <input
                        style="flex:1;min-width:200px;font-family:var(--mono)"
                        prop:value=move || path_input.get()
                        on:input=move |ev| path_input.set(event_target_value(&ev))
                        on:keydown=move |ev| {
                            if ev.key() == "Enter" { load_dir(path_input.get()); }
                        }
                    />
                    <button class="btn ghost" on:click=move |_| load_dir(path_input.get())>"Go"</button>
                    <button class="icon-btn" title="Refresh" aria-label="Refresh" on:click=move |_| load_dir(current_dir.get())>
                        <Ico icon=Icon::Refresh size=15 />
                    </button>
                </div>

                <div class="row">
                    <input
                        placeholder="New folder name"
                        prop:value=move || new_dir_name.get()
                        on:input=move |ev| new_dir_name.set(event_target_value(&ev))
                    />
                    <button class="btn ghost key-btn" disabled=move || new_dir_name.get().trim().is_empty() on:click=move |_| {
                        let full = join_path(&current_dir.get(), new_dir_name.get().trim());
                        spawn_local(async move {
                            match ipc::invoke::<_, ()>("files_mkdir", &PathArgs { device_id, path: full.clone() }).await {
                                Ok(()) => {
                                    status_msg.set(Some(format!("Created {full}")));
                                    new_dir_name.set(String::new());
                                    load_dir(current_dir.get());
                                }
                                Err(e) => action_err.set(Some(e)),
                            }
                        });
                    }>
                        <Ico icon=Icon::Plus size=13 />
                        <span>"Folder"</span>
                    </button>

                    <input
                        placeholder="Local file path to upload…"
                        style="min-width:220px"
                        prop:value=move || local_upload_path.get()
                        on:input=move |ev| local_upload_path.set(event_target_value(&ev))
                    />
                    <button class="btn ghost key-btn" disabled=move || local_upload_path.get().trim().is_empty() on:click=move |_| {
                        let lp = local_upload_path.get().trim().to_owned();
                        let fname = lp.rsplit(['/', '\\']).next().unwrap_or("upload.bin").to_owned();
                        let rp = join_path(&current_dir.get(), &fname);
                        spawn_local(async move {
                            match ipc::invoke::<_, u64>("files_upload", &UploadArgs { device_id, local_path: lp, remote_path: rp.clone() }).await {
                                Ok(n) => {
                                    status_msg.set(Some(format!("Uploaded {} to {rp}", format_bytes(n))));
                                    local_upload_path.set(String::new());
                                    load_dir(current_dir.get());
                                }
                                Err(e) => action_err.set(Some(e)),
                            }
                        });
                    }>"↑ Upload"</button>

                    <input
                        placeholder="Local folder for downloads…"
                        style="min-width:200px"
                        prop:value=move || local_download_dir.get()
                        on:input=move |ev| local_download_dir.set(event_target_value(&ev))
                    />
                </div>

                {move || status_msg.get().map(|m| view! { <div class="banner"><b>{m}</b></div> })}
                {move || action_err.get().map(error_banner)}

                {move || confirm_del.get().map(|entry| {
                    let p = entry.path.clone();
                    let is_dir = entry.is_dir;
                    view! {
                        <div class="banner error row between">
                            <span>{format!("Delete `{}`?", entry.name)}</span>
                            <div class="row">
                                <button class="btn ghost" on:click=move |_| confirm_del.set(None)>"Cancel"</button>
                                <button class="btn" on:click=move |_| {
                                    let p = p.clone();
                                    confirm_del.set(None);
                                    spawn_local(async move {
                                        match ipc::invoke::<_, ()>("files_delete", &DeleteArgs { device_id, path: p.clone(), is_dir }).await {
                                            Ok(()) => {
                                                status_msg.set(Some(format!("Deleted {p}")));
                                                load_dir(current_dir.get());
                                            }
                                            Err(e) => action_err.set(Some(e)),
                                        }
                                    });
                                }>"Delete"</button>
                            </div>
                        </div>
                    }
                })}

                {move || rename_target.get().map(|(old_path, new_name)| {
                    let name_sig = RwSignal::new(new_name);
                    view! {
                        <div class="banner row between">
                            <div class="row" style="flex:1">
                                <b>"Rename:"</b>
                                <input prop:value=move || name_sig.get() on:input=move |ev| name_sig.set(event_target_value(&ev)) />
                            </div>
                            <div class="row">
                                <button class="btn ghost" on:click=move |_| rename_target.set(None)>"Cancel"</button>
                                <button class="btn" on:click=move |_| {
                                    let np = join_path(&parent_dir(&old_path), name_sig.get().trim());
                                    let op = old_path.clone();
                                    rename_target.set(None);
                                    spawn_local(async move {
                                        match ipc::invoke::<_, ()>("files_rename", &RenameArgs { device_id, old_path: op, new_path: np }).await {
                                            Ok(()) => load_dir(current_dir.get()),
                                            Err(e) => action_err.set(Some(e)),
                                        }
                                    });
                                }>"Save"</button>
                            </div>
                        </div>
                    }
                })}

                {move || match entries.get() {
                    None => view! { <p class="muted">"Listing directory…"</p> }.into_any(),
                    Some(Err(e)) => error_banner(e).into_any(),
                    Some(Ok(list)) => view! {
                        <div class="table-wrap">
                            <table>
                                <thead><tr><th>"Name"</th><th>"Size"</th><th>"Actions"</th></tr></thead>
                                <tbody>
                                    {list.into_iter().map(|e| {
                                        let open_p = e.path.clone();
                                        let edit_p = e.path.clone();
                                        let dl_p = e.path.clone();
                                        let dl_name = e.name.clone();
                                        let ren_p = e.path.clone();
                                        let ren_n = e.name.clone();
                                        let del_e = e.clone();
                                        let is_dir = e.is_dir;
                                        view! {
                                            <tr>
                                                <td>
                                                    {if is_dir {
                                                        view! {
                                                            <button class="btn ghost key-btn" on:click=move |_| load_dir(open_p.clone())>
                                                                <Ico icon=Icon::Folder size=13 />
                                                                <span>{e.name}</span>
                                                            </button>
                                                        }.into_any()
                                                    } else {
                                                        view! {
                                                            <span class="row" style="gap:6px">
                                                                <Ico icon=Icon::File size=13 />
                                                                <span>{e.name}</span>
                                                            </span>
                                                        }.into_any()
                                                    }}
                                                </td>
                                                <td class="muted">{if is_dir { "-".into() } else { format_bytes(e.size) }}</td>
                                                <td>
                                                    <div class="row">
                                                        {(!is_dir).then(|| view! {
                                                            <button class="btn ghost key-btn" on:click=move |_| open_editor(edit_p.clone())>"Edit"</button>
                                                        })}
                                                        {(!is_dir).then(|| view! {
                                                            <button class="btn ghost key-btn" on:click=move |_| {
                                                                let dir = local_download_dir.get();
                                                                if dir.trim().is_empty() {
                                                                    action_err.set(Some(ErrorInfo::new(
                                                                        pinas_protocol::ErrorKind::InvalidInput,
                                                                        "Enter a local download folder path above first.",
                                                                        None,
                                                                    )));
                                                                    return;
                                                                }
                                                                let sep = if dir.contains('\\') { '\\' } else { '/' };
                                                                let lp = format!("{}{sep}{dl_name}", dir.trim_end_matches(['/', '\\']));
                                                                let rp = dl_p.clone();
                                                                spawn_local(async move {
                                                                    match ipc::invoke::<_, u64>("files_download", &DownloadArgs { device_id, remote_path: rp, local_path: lp.clone() }).await {
                                                                        Ok(n) => status_msg.set(Some(format!("Downloaded {} to {lp}", format_bytes(n)))),
                                                                        Err(e) => action_err.set(Some(e)),
                                                                    }
                                                                });
                                                            }>"↓ Download"</button>
                                                        })}
                                                        <button class="btn ghost key-btn" on:click=move |_| rename_target.set(Some((ren_p.clone(), ren_n.clone())))>"Rename"</button>
                                                        <button class="btn ghost danger key-btn" on:click=move |_| confirm_del.set(Some(del_e.clone()))>"Delete"</button>
                                                    </div>
                                                </td>
                                            </tr>
                                        }
                                    }).collect_view()}
                                </tbody>
                            </table>
                        </div>
                    }.into_any(),
                }}
            </div>

            {move || editing.get().map(|(path, content)| {
                let text_sig = RwSignal::new(content);
                let save_path = path.clone();
                view! {
                    <div class="card stack">
                        <div class="row between">
                            <div>
                                <h3>"Text Editor"</h3>
                                <code class="sub">{path}</code>
                            </div>
                            <div class="row">
                                <button class="btn ghost" on:click=move |_| editing.set(None)>"Close"</button>
                                <button class="btn" on:click=move |_| {
                                    let p = save_path.clone();
                                    let c = text_sig.get();
                                    spawn_local(async move {
                                        match ipc::invoke::<_, ()>("files_write_text", &WriteTextArgs { device_id, path: p.clone(), content: c }).await {
                                            Ok(()) => {
                                                status_msg.set(Some(format!("Saved {p}")));
                                                editing.set(None);
                                                load_dir(current_dir.get());
                                            }
                                            Err(e) => action_err.set(Some(e)),
                                        }
                                    });
                                }>"Save file"</button>
                            </div>
                        </div>
                        <textarea
                            class="editor-box"
                            prop:value=move || text_sig.get()
                            on:input=move |ev| text_sig.set(event_target_value(&ev))
                        ></textarea>
                    </div>
                }
            })}
        </div>
    }
}
