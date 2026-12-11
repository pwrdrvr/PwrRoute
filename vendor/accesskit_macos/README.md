# AccessKit macOS adapter

This is the macOS adapter for [AccessKit](https://accesskit.dev/). It exposes an AccessKit accessibility tree through the Cocoa `NSAccessibility` protocol.

## Known issues

- The selected state of ListBox items is not reported ([#520](https://github.com/AccessKit/accesskit/issues/520))

## PwrRoute backport

This copy of accesskit_macos 0.26.3 includes the macOS adapter change from
[AccessKit PR 835](https://github.com/AccessKit/accesskit/pull/835). It preserves
AppKit's key-value observers when a GPUI window closes. Remove the Cargo patch
when the active GPUI backend uses accesskit_macos 0.27.2 or newer.
