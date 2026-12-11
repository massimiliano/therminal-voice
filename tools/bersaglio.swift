// App bersaglio per le prove end to end.
//
// Mostra un campo di testo, si mette in primo piano e prende il fuoco della
// tastiera. Ogni volta che il contenuto cambia lo riscrive su file, cosi lo
// script di prova puo leggere quello che l'app di dettatura ha davvero
// inserito, invece di fidarsi dei log.

import AppKit

let outputPath = CommandLine.arguments.count > 1
    ? CommandLine.arguments[1]
    : "/tmp/bersaglio.txt"

final class Delegate: NSObject, NSApplicationDelegate, NSTextViewDelegate {
    var window: NSWindow!
    var textView: NSTextView!

    func applicationDidFinishLaunching(_ notification: Notification) {
        window = NSWindow(
            contentRect: NSRect(x: 200, y: 200, width: 620, height: 260),
            styleMask: [.titled, .closable],
            backing: .buffered,
            defer: false
        )
        window.title = "Bersaglio prove"

        let scroll = NSScrollView(frame: window.contentView!.bounds)
        scroll.autoresizingMask = [.width, .height]
        scroll.hasVerticalScroller = true

        textView = NSTextView(frame: scroll.bounds)
        textView.autoresizingMask = [.width]
        textView.isEditable = true
        textView.isRichText = false
        textView.font = NSFont.monospacedSystemFont(ofSize: 13, weight: .regular)
        textView.delegate = self
        scroll.documentView = textView

        window.contentView!.addSubview(scroll)

        // Senza barra dei menu Cmd+V non arriva da nessuna parte: AppKit smista le
        // combinazioni con i tasti equivalenti del menu principale. Un'app vera ce
        // l'ha, quindi il bersaglio deve averla, altrimenti la prova misura un
        // difetto del bersaglio invece che dell'app di dettatura.
        buildMenu()

        window.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps: true)

        // Il campo deve avere il fuoco della tastiera, altrimenti un Cmd+V
        // sintetico non finisce da nessuna parte.
        window.makeFirstResponder(textView)
        write("")
    }

    func buildMenu() {
        let mainMenu = NSMenu()

        let appItem = NSMenuItem()
        let appMenu = NSMenu()
        appMenu.addItem(withTitle: "Esci", action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q")
        appItem.submenu = appMenu
        mainMenu.addItem(appItem)

        let editItem = NSMenuItem()
        let editMenu = NSMenu(title: "Modifica")
        editMenu.addItem(withTitle: "Taglia", action: #selector(NSText.cut(_:)), keyEquivalent: "x")
        editMenu.addItem(withTitle: "Copia", action: #selector(NSText.copy(_:)), keyEquivalent: "c")
        editMenu.addItem(withTitle: "Incolla", action: #selector(NSText.paste(_:)), keyEquivalent: "v")
        editMenu.addItem(withTitle: "Seleziona tutto", action: #selector(NSText.selectAll(_:)), keyEquivalent: "a")
        editItem.submenu = editMenu
        mainMenu.addItem(editItem)

        NSApp.mainMenu = mainMenu
    }

    func textDidChange(_ notification: Notification) {
        write(textView.string)
    }

    func write(_ content: String) {
        try? content.write(toFile: outputPath, atomically: true, encoding: .utf8)
    }
}

let app = NSApplication.shared
app.setActivationPolicy(.regular)
let delegate = Delegate()
app.delegate = delegate
app.run()
