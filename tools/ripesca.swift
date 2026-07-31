// Ctrl+Cmd+V: la scorciatoia che rimette l'ultima dettatura al cursore.
import CoreGraphics
import Foundation

let src = CGEventSource(stateID: .hidSystemState)
let flags: CGEventFlags = [.maskCommand, .maskControl]

if let giu = CGEvent(keyboardEventSource: src, virtualKey: 0x09, keyDown: true) {
    giu.flags = flags
    giu.post(tap: .cghidEventTap)
}
usleep(30_000)
if let su = CGEvent(keyboardEventSource: src, virtualKey: 0x09, keyDown: false) {
    su.flags = flags
    su.post(tap: .cghidEventTap)
}
