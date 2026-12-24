//! Context-aware Help & About slide-over drawer.

use crate::app::Route;
use crate::icons::{Ico, Icon};
use crate::ipc::NoArgs;
use crate::pages::{Loaded, fetch, render};
use leptos::prelude::*;
use pinas_protocol::AppInfo;

fn screen_tips(route: Route) -> (&'static str, &'static [&'static str]) {
    match route {
        Route::Devices => (
            "Devices",
            &[
                "Add a Raspberry Pi over USB cable, Wi-Fi/LAN, or its own hotspot.",
                "Select a device card to open telemetry, network, storage, agents, files, and shell.",
                "PiNAS swaps your initial login password for a managed SSH key on onboarding.",
            ],
        ),
        Route::AddDevice => (
            "Add Pi",
            &[
                "Select your board so PiNAS only offers supported features.",
                "Blank SD cards can jump straight to Flash on desktop.",
                "Verify the SSH host fingerprint once; PiNAS alerts you if it ever changes.",
            ],
        ),
        Route::Device(_) => (
            "Device Control",
            &[
                "Use the top tabs to switch between telemetry, network, storage, agent chat, services, files, logs, and terminal.",
                "Reboot from Dashboard waits automatically until the Pi comes back online.",
                "All commands executed by PiNAS are logged under Activity with secrets redacted.",
            ],
        ),
        Route::Flash => (
            "Flash",
            &[
                "Download official Raspberry Pi OS images with SHA-256 verification.",
                "Pre-configure Wi-Fi, user, SSH, and USB gadget access via cloud-init before first boot.",
                "Internal system and boot drives are excluded; raw flashing requires desktop OS privileges.",
            ],
        ),
        Route::Agents => (
            "Agents",
            &[
                "ZeroClaw is one built-in preset alongside Generic ACP, Ollama, OpenAI-compatible APIs, and custom CLIs.",
                "Open any device and select its Agent tab to save profiles, test connectivity, or chat.",
            ],
        ),
        Route::Recipes => (
            "Recipes",
            &[
                "Recipes are reversible setups filtered by board capabilities.",
                "Open a device and switch to its Recipes tab to configure, apply, or roll back.",
            ],
        ),
        Route::Boards => (
            "Boards",
            &[
                "Capability matrix showing which features each Raspberry Pi model supports.",
                "Verified boards have been tested end-to-end on real hardware.",
            ],
        ),
    }
}

#[component]
pub fn HelpDrawer(open: RwSignal<bool>, route: RwSignal<Route>) -> impl IntoView {
    let info: Loaded<AppInfo> = fetch("app_info", NoArgs {});

    view! {
        {move || open.get().then(|| {
            let (title, tips) = screen_tips(route.get());
            view! {
                <div class="help-backdrop" on:click=move |_| open.set(false)></div>
                <aside class="help-drawer" role="dialog" aria-label="Help">
                    <div class="help-head">
                        <h3>"Help"</h3>
                        <button
                            class="icon-btn"
                            title="Close"
                            aria-label="Close help"
                            on:click=move |_| open.set(false)
                        >
                            <Ico icon=Icon::Close size=16 />
                        </button>
                    </div>
                    <div class="help-body">
                        <section class="help-section">
                            <div class="help-label">{format!("This screen · {title}")}</div>
                            <ul class="help-list">
                                {tips.iter().map(|t| view! { <li>{*t}</li> }).collect_view()}
                            </ul>
                        </section>

                        <section class="help-section">
                            <div class="help-label">"Guides"</div>

                            <details class="help-topic">
                                <summary>"Connecting (USB / Wi-Fi / Hotspot)"</summary>
                                <p>
                                    "Reach your Pi over USB gadget ("<code>"10.55.0.1"</code>"), Wi-Fi/LAN mDNS hostname, or its concurrent hotspot ("<code>"192.168.4.1"</code>"). PiNAS tries endpoints in priority order and uses key-based SSH after onboarding."
                                </p>
                            </details>

                            <details class="help-topic">
                                <summary>"AI Agents"</summary>
                                <p>
                                    "Bring your own agent (ADR-0004): ZeroClaw, Generic ACP, Ollama via SSH tunnel, OpenAI-compatible HTTP endpoints, or custom CLIs. ACP agents run over SSH stdio with zero open ports."
                                </p>
                            </details>

                            <details class="help-topic">
                                <summary>"Recipes & Safety"</summary>
                                <p>
                                    "Recipes check board capabilities before running, snapshot modified files to "<code>"/var/lib/pinas/"</code>", and arm a 3-minute auto-rollback watchdog for high-risk network changes."
                                </p>
                            </details>

                            <details class="help-topic">
                                <summary>"NAS & Storage"</summary>
                                <p>
                                    "System and boot disks are protected from formatting. External drives mount by UUID with "<code>"nofail"</code>", support SMART checks, and expose Samba/Time Machine shares and NFS exports."
                                </p>
                            </details>

                            <details class="help-topic">
                                <summary>"About PiNAS"</summary>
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
                    </div>
                </aside>
            }
        })}
    }
}
