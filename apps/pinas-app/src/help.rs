//! Context-aware Help & About slide-over drawer.

use crate::app::Route;
use crate::i18n::{Lang, tr};
use crate::icons::{Ico, Icon};
use crate::ipc::NoArgs;
use crate::pages::{Loaded, fetch, render};
use crate::sound::{self, Sfx};
use leptos::prelude::*;
use pinas_protocol::AppInfo;
use wasm_bindgen::JsCast as _;
use wasm_bindgen::closure::Closure;

fn screen_tips(route: Route) -> (&'static str, &'static [&'static str]) {
    match route {
        Route::Devices => (
            "nav.devices",
            &[
                "Add a Raspberry Pi over USB cable, Wi-Fi/LAN, or its own hotspot.",
                "Select a device card to open telemetry, network, storage, agents, files, and shell.",
                "PiNAS swaps your initial login password for a managed SSH key on onboarding.",
            ],
        ),
        Route::AddDevice => (
            "action.add_pi",
            &[
                "Select your board so PiNAS only offers supported features.",
                "Blank SD cards can jump straight to Flash on desktop.",
                "Verify the SSH host fingerprint once; PiNAS alerts you if it ever changes.",
            ],
        ),
        Route::Device(_) => (
            "nav.devices",
            &[
                "Use the top tabs to switch between telemetry, network, storage, agent chat, services, files, logs, and terminal.",
                "Reboot from Dashboard waits automatically until the Pi comes back online.",
                "All commands executed by PiNAS are logged under Activity with secrets redacted.",
            ],
        ),
        Route::Flash => (
            "nav.flash",
            &[
                "Download official Raspberry Pi OS images with SHA-256 verification.",
                "Pre-configure Wi-Fi, user, SSH, and USB gadget access via cloud-init before first boot.",
                "Internal system and boot drives are excluded; raw flashing requires desktop OS privileges.",
            ],
        ),
        Route::Catalog => (
            "nav.catalog",
            &[
                "Browse supported AI agents, reversible recipes, and Raspberry Pi board capabilities.",
                "Tap any agent or recipe row to reveal its summary and default command.",
                "To run a recipe or chat with an agent, open a connected Pi in Devices.",
            ],
        ),
    }
}

#[component]
pub fn HelpDrawer(open: RwSignal<bool>, route: RwSignal<Route>) -> impl IntoView {
    let info: Loaded<AppInfo> = fetch("app_info", NoArgs {});
    let lang = expect_context::<RwSignal<Lang>>();
    let sound_on = expect_context::<RwSignal<bool>>();

    // Close drawer on Escape key.
    let key_cb = Closure::<dyn FnMut(web_sys::KeyboardEvent)>::new(move |ev: web_sys::KeyboardEvent| {
        if ev.key() == "Escape" && open.get_untracked() {
            sound::play(Sfx::Tap);
            open.set(false);
        }
    });
    if let Some(doc) = web_sys::window().and_then(|w| w.document()) {
        let _ = doc.add_event_listener_with_callback("keydown", key_cb.as_ref().unchecked_ref());
    }
    let key_cb = StoredValue::new_local(key_cb);
    on_cleanup(move || {
        key_cb.with_value(|cb| {
            if let Some(doc) = web_sys::window().and_then(|w| w.document()) {
                let _ = doc.remove_event_listener_with_callback("keydown", cb.as_ref().unchecked_ref());
            }
        });
    });

    let close_drawer = move |_| {
        sound::play(Sfx::Tap);
        open.set(false);
    };

    view! {
        {move || open.get().then(|| {
            let (title_key, tips) = screen_tips(route.get());
            let l = lang.get();
            view! {
                <div class="help-backdrop" on:click=close_drawer></div>
                <aside class="help-drawer" role="dialog" aria-modal="true" aria-label=tr(l, "nav.help")>
                    <div class="help-head">
                        <h3>{tr(l, "nav.help")}</h3>
                        <button
                            class="icon-btn"
                            title=tr(l, "action.close")
                            aria-label=tr(l, "action.close")
                            on:click=close_drawer
                        >
                            <Ico icon=Icon::Close size=16 />
                        </button>
                    </div>
                    <div class="help-body">
                        <section class="help-section">
                            <div class="help-label">{format!("{} · {}", tr(l, "help.this_screen"), tr(l, title_key))}</div>
                            <ul class="help-list">
                                {tips.iter().map(|t| view! { <li>{*t}</li> }).collect_view()}
                            </ul>
                        </section>

                        <section class="help-section">
                            <div class="help-label">{tr(l, "help.guides")}</div>

                            <details class="help-topic">
                                <summary>{tr(l, "guide.connect")}</summary>
                                <p>
                                    "Reach your Pi over USB gadget ("<code>"10.55.0.1"</code>"), Wi-Fi/LAN mDNS hostname, or its concurrent hotspot ("<code>"192.168.4.1"</code>"). PiNAS tries endpoints in priority order and uses key-based SSH after onboarding."
                                </p>
                            </details>

                            <details class="help-topic">
                                <summary>{tr(l, "guide.agents")}</summary>
                                <p>
                                    "Bring your own agent (ADR-0004): ZeroClaw, Generic ACP, Ollama via SSH tunnel, OpenAI-compatible HTTP endpoints, or custom CLIs. ACP agents run over SSH stdio with zero open ports."
                                </p>
                            </details>

                            <details class="help-topic">
                                <summary>{tr(l, "guide.recipes")}</summary>
                                <p>
                                    "Recipes check board capabilities before running, snapshot modified files to "<code>"/var/lib/pinas/"</code>", and arm a 3-minute auto-rollback watchdog for high-risk network changes."
                                </p>
                            </details>

                            <details class="help-topic">
                                <summary>{tr(l, "guide.storage")}</summary>
                                <p>
                                    "System and boot disks are protected from formatting. External drives mount by UUID with "<code>"nofail"</code>", support SMART checks, and expose Samba/Time Machine shares and NFS exports."
                                </p>
                            </details>

                            <details class="help-topic">
                                <summary>{tr(l, "guide.about")}</summary>
                                <div class="stack" style="margin-top:8px">
                                    {render(info, |i| view! {
                                        <dl class="kv">
                                            <dt>"Version"</dt><dd>{i.version}</dd>
                                            <dt>"Platform"</dt><dd>{i.platform}</dd>
                                            <dt>"Arch"</dt><dd>{i.arch}</dd>
                                            <dt>"License"</dt><dd>"Apache-2.0"</dd>
                                        </dl>
                                    })}
                                    <div class="chip">"github.com/DuhItzAniket/PiNAS"</div>
                                </div>
                            </details>
                        </section>

                        <section class="help-section stack" style="margin-top:auto">
                            <div class="row between">
                                <span class="help-label">{tr(l, "help.sound")}</span>
                                <button
                                    class="btn ghost key-btn"
                                    on:click=move |_| {
                                        let next = !sound_on.get_untracked();
                                        sound_on.set(next);
                                        sound::apply(next);
                                        if next {
                                            sound::play(Sfx::Toggle);
                                        }
                                    }
                                >
                                    <Ico icon=if sound_on.get() { Icon::VolumeOn } else { Icon::VolumeOff } size=14 />
                                    <span>{if sound_on.get() { tr(l, "sound.on") } else { tr(l, "sound.off") }}</span>
                                </button>
                            </div>
                            <label class="help-label" for="pinas-lang-select">{tr(l, "help.language")}</label>
                            <select
                                id="pinas-lang-select"
                                class="lang-select"
                                aria-label=tr(l, "help.language")
                                on:change=move |ev| {
                                    let val = event_target_value(&ev);
                                    if let Some(next) = Lang::from_tag(&val) {
                                        sound::play(Sfx::Toggle);
                                        lang.set(next);
                                    }
                                }
                            >
                                {Lang::ALL.iter().copied().map(|item| {
                                    let selected = item == l;
                                    view! {
                                        <option value=item.code() selected=selected>
                                            {item.label()}
                                        </option>
                                    }
                                }).collect_view()}
                            </select>
                        </section>
                    </div>
                </aside>
            }
        })}
    }
}
