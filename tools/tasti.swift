// Iniettore di eventi da tastiera per le prove.
//
// Sottocomandi:
//   fndown            fn premuto (flagsChanged con maskSecondaryFn)
//   fnup              fn rilasciato
//   cmdv              Cmd+V con i soli flag di comando
//   cmdv-con-fn       Cmd+V mentre fn risulta ancora premuto: riproduce il
//                     fallimento classico delle app push-to-talk, dove il
//                     modificatore fisico contamina l'incolla sintetico.

import CoreGraphics
import Foundation

let fnVirtualKey: CGKeyCode = 0x3F
let vVirtualKey: CGKeyCode = 0x09

func source() -> CGEventSource? {
    CGEventSource(stateID: .hidSystemState)
}

func postFlags(_ flags: CGEventFlags) {
    guard let src = source(),
          let ev = CGEvent(keyboardEventSource: src, virtualKey: fnVirtualKey, keyDown: true)
    else { return }
    ev.type = .flagsChanged
    ev.flags = flags
    ev.post(tap: .cghidEventTap)
}

func postCmdV(extraFlags: CGEventFlags) {
    guard let src = source(),
          let down = CGEvent(keyboardEventSource: src, virtualKey: vVirtualKey, keyDown: true),
          let up = CGEvent(keyboardEventSource: src, virtualKey: vVirtualKey, keyDown: false)
    else { return }
    let flags: CGEventFlags = [.maskCommand, extraFlags]
    down.flags = flags
    up.flags = flags
    down.post(tap: .cghidEventTap)
    usleep(20_000)
    up.post(tap: .cghidEventTap)
}

let command = CommandLine.arguments.count > 1 ? CommandLine.arguments[1] : ""

switch command {
case "fndown":
    postFlags(.maskSecondaryFn)
case "fnup":
    postFlags(CGEventFlags(rawValue: 0))
case "cmdv":
    postCmdV(extraFlags: CGEventFlags(rawValue: 0))
case "cmdv-con-fn":
    postCmdV(extraFlags: .maskSecondaryFn)
default:
    FileHandle.standardError.write("sottocomando sconosciuto: \(command)\n".data(using: .utf8)!)
    exit(2)
}
