// Iniettore di eventi da tastiera e da mouse per le prove.
//
// Sottocomandi:
//   fndown            fn premuto (flagsChanged con maskSecondaryFn)
//   fnup              fn rilasciato
//   fnbounce          fn rilasciato e ripremuto dopo 25 ms: il dito che si
//                     allenta un istante a meta frase. Sta in un comando solo
//                     perche lanciare due processi mette fra i due eventi il
//                     tempo di avvio del secondo, che da solo supera la soglia
//                     che la prova vuole misurare.
//   fnshift           fn ancora premuto, e in piu Shift: un dito che sfiora un
//                     modificatore mentre si detta. Dopo va mandato di nuovo
//                     `fndown`, che equivale a lasciare Shift.
//   ripesca           Ctrl+Cmd+V, la scorciatoia che riprende l'ultima
//                     dettatura
//   cmdv              Cmd+V con i soli flag di comando
//   cmdv-con-fn       Cmd+V mentre fn risulta ancora premuto: riproduce il
//                     fallimento classico delle app push-to-talk, dove il
//                     modificatore fisico contamina l'incolla sintetico.
//
// E il mouse, per provare la pill. Le coordinate sono punti dello schermo,
// con l'origine in alto a sinistra:
//   dove              stampa dove sta il puntatore adesso
//   vai X Y           porta il puntatore lì
//   clic X Y          porta il puntatore lì, aspetta che la pill se ne
//                     accorga, e fa un clic
//   doppio X Y        come sopra, due clic
//   trascina X1 Y1 X2 Y2   preme in un punto, trascina fino all'altro, rilascia

import CoreGraphics
import Foundation

let fnVirtualKey: CGKeyCode = 0x3F
let vVirtualKey: CGKeyCode = 0x09

func source() -> CGEventSource? {
    CGEventSource(stateID: .hidSystemState)
}

func postFlags(_ flags: CGEventFlags, settle: Bool = true) {
    guard let src = source(),
          let ev = CGEvent(keyboardEventSource: src, virtualKey: fnVirtualKey, keyDown: true)
    else { return }
    ev.type = .flagsChanged
    ev.flags = flags
    ev.post(tap: .cghidEventTap)
    // L'evento parte verso il window server e questo processo finisce subito
    // dopo: senza un attimo di attesa, ogni tanto finisce prima che l'evento sia
    // stato consegnato, e l'evento sparisce. Si vedeva come una pressione mai
    // arrivata o, peggio, come un rilascio mancato che lasciava la dettatura
    // aperta per mezzo minuto: tre eventi persi su ventidue in una corsa.
    if settle {
        usleep(60_000)
    }
}

func postCmdV(extraFlags: CGEventFlags) {
    guard let src = source(),
          let down = CGEvent(keyboardEventSource: src, virtualKey: vVirtualKey, keyDown: true),
          let up = CGEvent(keyboardEventSource: src, virtualKey: vVirtualKey, keyDown: false)
    else { return }
    let flags: CGEventFlags = CGEventFlags(rawValue: CGEventFlags.maskCommand.rawValue | extraFlags.rawValue)
    down.flags = flags
    up.flags = flags
    down.post(tap: .cghidEventTap)
    usleep(20_000)
    up.post(tap: .cghidEventTap)
    usleep(60_000)
}

func posta(_ tipo: CGEventType, _ punto: CGPoint, clic: Int64 = 1) {
    guard let src = source(),
          let ev = CGEvent(mouseEventSource: src, mouseType: tipo, mouseCursorPosition: punto, mouseButton: .left)
    else { return }
    ev.setIntegerValueField(.mouseEventClickState, value: clic)
    ev.post(tap: .cghidEventTap)
}

/// Porta il puntatore in un punto e ce lo lascia fermo. La pill guarda dove
/// sta il puntatore qualche volta al secondo: un clic arrivato prima che se
/// ne accorga passa a quello che c'è sotto, ed è giusto così.
func vai(_ punto: CGPoint, fermo: UInt32 = 450_000) {
    posta(.mouseMoved, punto)
    usleep(fermo)
}

func clic(_ punto: CGPoint, volte: Int) {
    vai(punto)
    for numero in 1...volte {
        posta(.leftMouseDown, punto, clic: Int64(numero))
        usleep(40_000)
        posta(.leftMouseUp, punto, clic: Int64(numero))
        usleep(110_000)
    }
    usleep(60_000)
}

func trascina(da: CGPoint, a: CGPoint) {
    vai(da)
    posta(.leftMouseDown, da)
    usleep(120_000)
    let passi = 24
    for passo in 1...passi {
        let t = CGFloat(passo) / CGFloat(passi)
        posta(.leftMouseDragged, CGPoint(x: da.x + (a.x - da.x) * t, y: da.y + (a.y - da.y) * t))
        usleep(16_000)
    }
    usleep(150_000)
    posta(.leftMouseUp, a)
    usleep(120_000)
}

func numero(_ indice: Int) -> CGFloat {
    guard CommandLine.arguments.count > indice, let valore = Double(CommandLine.arguments[indice]) else {
        FileHandle.standardError.write("manca una coordinata\n".data(using: .utf8)!)
        exit(2)
    }
    return CGFloat(valore)
}

let command = CommandLine.arguments.count > 1 ? CommandLine.arguments[1] : ""

switch command {
case "fndown":
    postFlags(.maskSecondaryFn)
case "fnup":
    postFlags(CGEventFlags(rawValue: 0))
case "fnbounce":
    postFlags(CGEventFlags(rawValue: 0), settle: false)
    usleep(25_000)
    postFlags(.maskSecondaryFn)
case "fnshift":
    postFlags([.maskSecondaryFn, .maskShift])
case "ripesca":
    postCmdV(extraFlags: .maskControl)
case "cmdv":
    postCmdV(extraFlags: CGEventFlags(rawValue: 0))
case "cmdv-con-fn":
    postCmdV(extraFlags: .maskSecondaryFn)
case "dove":
    let punto = CGEvent(source: nil)?.location ?? .zero
    print("\(Int(punto.x)) \(Int(punto.y))")
case "vai":
    vai(CGPoint(x: numero(2), y: numero(3)))
case "clic":
    clic(CGPoint(x: numero(2), y: numero(3)), volte: 1)
case "doppio":
    clic(CGPoint(x: numero(2), y: numero(3)), volte: 2)
case "trascina":
    trascina(da: CGPoint(x: numero(2), y: numero(3)), a: CGPoint(x: numero(4), y: numero(5)))
default:
    FileHandle.standardError.write("sottocomando sconosciuto: \(command)\n".data(using: .utf8)!)
    exit(2)
}
