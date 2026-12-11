# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.3.14](https://github.com/spanlane/blitz-host/compare/blitz-host-v0.1.0...blitz-host-v0.3.14) - 2026-12-11

### Added

- *(blitz-host)* forward DomEventData::Submit and Change in HostDioxusEventHandler (v0.3.5)
- *(blitz-host)* decouple Dioxus Native service loop from RedrawRequested via async VDom waker
- *(blitz-host)* add focus-visible and pointer-capture support and bump to v0.3.1
- relocate host action dispatching and align with keyboard-types 0.7
- release blitz-host 0.2.0 with dynamic ServiceWaker lifecycle and Blitz v0.2.3 parity
- update Blitz dependencies to techton-main-v0.2.0 and bump anyrender to 0.14.0 (v0.1.5)
- update dependencies to techton-main-v0.1.0 and wgpu_context-v0.9.1-win-policy (v0.1.4)
- *(transport)* harden Windows transport lane with Named Pipes and native runner attach
- *(blitz-host)* add inspect -o optional spill and DOM-standard click resolution semantics
- *(blitz-host)* implement host ambiguity guard and consolidate cli connection plumbing
- *(blitz-host)* implement querySelector CSS selector targeting and live proof
- *(blitz-host)* simplify capture to mandatory output file and metadata JSON
- implement subtree and node-level visual crop capture with live native proof
- implement core mouse, pointer, and wheel interaction lane with live E2E proof
- implement bounded core keyboard action lane and blitz-host key CLI subcommand
- implement visual capture lane and blitz-host capture CLI subcommand
- implement Focus and SetValue actions with live native E2E state verification
- implement blitz-host list and --pid targeting with future window readiness
- make blitz-host active by default in feature-enabled dev lane and remove --debug-control requirement
- *(blitz-host)* add BlitzHost root wrapper and one-line debug injection model

### Fixed

- *(blitz-host)* construct submit form entries via BaseDocument::construct_form_entry_list
- *(dioxus-native)* align dioxus-vdom 0.8.0-alpha.4 and wrap NativeWheelData on wheel dispatch
- *(blitz-host)* remove redundant resolve(0.0) in service_turn and sync blitz tag to techton-main-v0.3.4
- *(blitz-host)* wake macOS main CFRunLoop from event-driven IPC waker
- *(blitz-host)* subtract viewport_scroll in node capture and add scrollIntoView action
- *(blitz-host)* populate BlitzWheelEvent phase and source for upstream blitz sync
- *(blitz-host)* honor prevent_default and Space key in HTML keyboard activation
- *(blitz-host)* construct synthetic keyboard event using dioxus-native-dom helper
- *(blitz-host)* completely eliminate data_base64 from capture protocol and architecture

### Other

- *(blitz-host)* pin spanlane-main-v0.3.14 + stylo dogfood.1 and bump to v0.3.14
- *(blitz-host)* adapt to AnyRender 0.16, Blitz #1831 Timestamp, and #1866 UiEvent APIs
- migrate blitz-host references and metadata from techton to spanlane
- *(readme)* add MIT/Apache-2.0 licenses, update BlitzHost example, and remove ephemeral notes
- *(blitz-host)* sync blitz techton-main-v0.3.13 and bump to v0.3.12
- *(blitz-host)* sync blitz techton-main-v0.3.12 and bump to v0.3.11
- *(blitz-host)* sync blitz techton-main-v0.3.11 (Dioxus 0.8.0-alpha.4) and bump to v0.3.10
- *(blitz-host)* sync blitz to techton-main-v0.3.10 and bump to v0.3.9
- *(blitz-host)* sync blitz to techton-main-v0.3.9 and bump to v0.3.8
- *(blitz-host)* bump to v0.3.7
- Merge branch 'fix/scroll-capture-viewport'
- *(blitz-host)* sync blitz tag to techton-main-v0.3.8 and bump to v0.3.6
- *(blitz-host)* sync blitz tag to techton-main-v0.3.7 and bump to v0.3.4
- *(blitz-host)* sync blitz tag to techton-main-v0.3.6 and bump to v0.3.3
- *(blitz-host)* bump to v0.3.2 and remove local blitz path patch
- *(blitz-host)* sync blitz tag to techton-main-v0.3.5
- *(deps)* upgrade blitz-host to techton-main-v0.3.0 and Dioxus 0.8.0-alpha.3
- *(deps)* bump blitz dependencies to techton-main-v0.2.6
- *(deps)* update blitz to techton-main-v0.2.2
- *(deps)* update blitz to techton-main-v0.2.1
- *(release)* bump blitz-host workspace version to 0.1.3
- release blitz-host v0.1.2 with explicit git tag blitz dependencies
- release blitz-host v0.1.1 with blitz tag v0.3.0-alpha.2
