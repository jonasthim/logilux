# G HUB reference-driven native interface

The user rejected the current generic appearance and explicitly requests the
missing Blue VO!CE capabilities as part of the full Rust application. Continue
the established platform and reference without another approval questionnaire.
This design covers presentation; native DSP recovery proceeds independently.

## Visual direction

Follow the observed G HUB device pages: black canvas #080808, charcoal controls
#202020, raised #303030, rules #383838, white #f1f1f1 and cyan #00b8ed. Use
bundled OFL Fira Sans regular/medium typography: 14px body, 12px supporting text,
28–34px device headings. The memorable element is the device itself, rendered
with original detailed vector geometry instead of the current generic icon.

Home centers an unboxed product gallery, with headset first and clear configure
and profile actions. An icon rail replaces the wide generic sidebar. Device
pages use a large model heading and real saved-profile selector, a contextual
headphones/microphone/device rail, a charcoal settings column and a black main
workspace. Headphones shows its five-band EQ prominently; microphone has its
own page with high-pass, EQ, dynamics and explicit capture lifecycle.

    model name                           profile selector     status
    icons | charcoal settings column | spacious black EQ/processing workspace
          |                          | footer Save / Apply / Discard

All existing controls stay reachable, including camera/macros/profile dialogs.
Use hover labels and accessible button names for icons. At940x640 and larger,
content remains scrollable/reachable. Keep profile revision/dirty protection,
explicit hardware Apply and explicit microphone Start. Never invent device
readings or advertise unavailable Blue VO!CE stages as working. Explain missing
features briefly where relevant; research detail belongs in diagnostics/docs.

## Alternatives and call

A token-only recolor leaves the rejected layout intact. A web replacement would
break the requested Rust desktop. Reorganize the existing egui views and keep
the service/DSP contracts. Visual changes use actual native screenshots and
interaction QA; do not add tests that merely assert style constants.
