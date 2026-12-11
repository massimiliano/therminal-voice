// Una finestra che sta sotto la pill e conta i clic che le arrivano.
//
// Serve a provare una cosa sola: che la tela trasparente della pill lasci
// passare i clic. La tela è larga quasi cinquecento punti e sta sopra tutto;
// se li intercettasse, una striscia di schermo smetterebbe di rispondere senza
// che si veda perché. Qui si mette una finestra esattamente sotto, si clicca,
// e si guarda chi ha ricevuto il clic.
//
// Non prende il fuoco e non attiva la sua app: un clic qui non deve togliere
// il cursore al campo in cui le altre prove scrivono.
//
// Compilare con:  swiftc -O sotto.swift -o sotto
//
//   ./sotto X Y LARGHEZZA ALTEZZA [file]
//
// Le coordinate sono punti dello schermo con l'origine in alto a sinistra. A
// ogni clic ricevuto aggiunge una riga al file (predefinito /tmp/sotto.txt).

import AppKit

guard CommandLine.arguments.count >= 5,
      let x = Double(CommandLine.arguments[1]),
      let y = Double(CommandLine.arguments[2]),
      let larghezza = Double(CommandLine.arguments[3]),
      let altezza = Double(CommandLine.arguments[4])
else {
    FileHandle.standardError.write("uso: sotto X Y LARGHEZZA ALTEZZA [file]\n".data(using: .utf8)!)
    exit(2)
}

let uscita = CommandLine.arguments.count > 5 ? CommandLine.arguments[5] : "/tmp/sotto.txt"
try? "".write(toFile: uscita, atomically: true, encoding: .utf8)

final class Superficie: NSView {
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }

    override func draw(_ dirtyRect: NSRect) {
        NSColor(calibratedWhite: 0.5, alpha: 0.25).setFill()
        dirtyRect.fill()
    }

    override func mouseDown(with event: NSEvent) {
        let punto = NSEvent.mouseLocation
        let riga = "clic \(Int(punto.x)) \(Int(punto.y))\n"
        if let file = FileHandle(forWritingAtPath: uscita) {
            file.seekToEndOfFile()
            file.write(riga.data(using: .utf8)!)
            file.closeFile()
        }
    }
}

let app = NSApplication.shared
app.setActivationPolicy(.accessory)

// AppKit conta dal basso, lo schermo delle prove dall'alto.
let alto = NSScreen.screens.first?.frame.height ?? 0
let cornice = NSRect(x: x, y: alto - y - altezza, width: larghezza, height: altezza)

let pannello = NSPanel(
    contentRect: cornice,
    styleMask: [.borderless, .nonactivatingPanel],
    backing: .buffered,
    defer: false
)
pannello.isOpaque = false
pannello.backgroundColor = .clear
pannello.hasShadow = false
// Sopra le finestre normali, sotto la pill (che sta al livello della barra
// di stato): così niente altro si mette in mezzo.
pannello.level = .floating
pannello.contentView = Superficie(frame: NSRect(origin: .zero, size: cornice.size))
pannello.orderFrontRegardless()

print("pronta")
fflush(stdout)
app.run()
