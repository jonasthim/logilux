# Native desktop visual direction

Build an equipment workspace centered on the user's actual devices. G HUB's device-first workflow is the reference; the interface and illustrations are original Rust rendering.

Palette: deep slate #10151c canvas, blue slate #18202a panels, raised slate #202b38 controls, cyan #5dc8db focus/accent, mist #e4edf3 text, steel #91a4b5 secondary text. Cyan reflects configurable device illumination rather than generic dashboard metrics. Large device silhouettes carry the visual emphasis; navigation and forms stay quiet.

Type: packaged egui proportional fonts, 28px page headings, 20px device names, 15px controls, small muted diagnostic text. Use sentence case and clear Save profile/Apply to device distinctions.

Layout: fixed top connection bar, 194px left navigation, spacious device gallery, focused configuration tabs, scrolling forms. Left-align copy and labels; center only device illustrations. Separate panels only where they group a device or saved preset.

    G HUB Linux                         Service / Refresh
    Devices          Your gear
    Games & profiles [headset illustration] [camera illustration]
    Macros           [Configure]            [Configure]
    Presets
    Community        Profile creation / active profile
    Settings

Review: avoid fictitious devices or fabricated battery numbers; live detection drives the gallery. Use original vector illustrations, no vendor fonts or artwork. Pending capabilities explain their concrete state, and save/apply are never conflated. Inspect actual rendered frames before delivery.
