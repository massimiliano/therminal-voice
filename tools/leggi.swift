// Legge quello che l'app vera mostra, senza catture dello schermo.
//
// Passa dall'accessibilità di macOS: elenca titoli, testi e controlli della
// finestra principale, oppure le voci del menu nella barra dei menu. Serve a
// rispondere a una domanda che il browser di sviluppo non può chiudere: "la
// finestra installata mostra davvero la nuova interfaccia?". Una cattura dello
// schermo fa comparire un avviso di sistema a chi sta usando il Mac, questa
// lettura no.
//
// Non chiede permessi: se il processo non è autorizzato all'accessibilità esce.
// Non stampa mai il contenuto dei campi di testo, che possono contenere una
// chiave API.
//
// Compilare con:  swiftc -O leggi.swift -o leggi
//
//   ./leggi                  la finestra principale, se è aperta
//   ./leggi 80               al massimo 80 righe
//   ./leggi 80 Motore        prima preme il pulsante "Motore", poi legge
//   ./leggi --menu           le voci del menu nella barra dei menu
//   ./leggi --pill           quello che la pill dice di sé in questo momento

import AppKit
import ApplicationServices

guard AXIsProcessTrusted() else {
    print("non autorizzato all'accessibilità")
    exit(3)
}
guard let app = NSWorkspace.shared.runningApplications.first(where: { $0.bundleIdentifier == "com.therminal.voice" }) else {
    print("Therminal Voice non è in esecuzione")
    exit(2)
}
let radice = AXUIElementCreateApplication(app.processIdentifier)
AXUIElementSetMessagingTimeout(radice, 5)

func attributo(_ elemento: AXUIElement, _ nome: String) -> AnyObject? {
    var valore: AnyObject?
    return AXUIElementCopyAttributeValue(elemento, nome as CFString, &valore) == .success ? valore : nil
}

func figli(_ elemento: AXUIElement) -> [AXUIElement] {
    attributo(elemento, kAXChildrenAttribute) as? [AXUIElement] ?? []
}

let argomenti = Array(CommandLine.arguments.dropFirst())

// --- Il menu nella barra dei menu ------------------------------------------

func stampaMenu(_ elemento: AXUIElement, _ livello: Int) {
    if livello > 6 { return }
    let ruolo = attributo(elemento, kAXRoleAttribute) as? String ?? "?"
    if ruolo == "AXMenuItem" {
        let titolo = attributo(elemento, kAXTitleAttribute) as? String ?? ""
        let attivo = attributo(elemento, kAXEnabledAttribute) as? Bool ?? true
        if titolo.isEmpty {
            print("  ----")
        } else {
            print("  " + titolo + (attivo ? "" : "  (non selezionabile)"))
        }
    }
    for figlio in figli(elemento) { stampaMenu(figlio, livello + 1) }
}

if argomenti.first == "--menu" {
    guard let barra = attributo(radice, "AXExtrasMenuBar") else {
        print("nessuna icona nella barra dei menu")
        exit(4)
    }
    print("menu nella barra dei menu:")
    stampaMenu(barra as! AXUIElement, 0)
    exit(0)
}

// --- La pill ----------------------------------------------------------------

/// La pill si descrive in una riga, per chi usa un lettore di schermo: "Pronta",
/// "In ascolto", il testo di un messaggio. È la stessa riga che si legge qui.
func descrizioniPill(_ elemento: AXUIElement, _ livello: Int, _ trovate: inout [String]) {
    if livello > 12 { return }
    for nome in [kAXDescriptionAttribute, kAXTitleAttribute, kAXValueAttribute] {
        if let testo = attributo(elemento, nome) as? String, testo.hasPrefix("Therminal Voice:") {
            trovate.append(testo)
            return
        }
    }
    for figlio in figli(elemento) { descrizioniPill(figlio, livello + 1, &trovate) }
}

if argomenti.first == "--pill" {
    guard let finestre = attributo(radice, kAXWindowsAttribute) as? [AXUIElement] else {
        print("nessuna finestra leggibile")
        exit(4)
    }
    // La pagina costruisce il suo albero di accessibilità solo quando qualcuno
    // lo chiede per la prima volta: la prima domanda può tornare vuota. Si
    // riprova per un paio di secondi prima di concludere che non c'è.
    for _ in 0..<14 {
        var trovate: [String] = []
        for finestra in finestre where (attributo(finestra, kAXSubroleAttribute) as? String) != "AXStandardWindow" {
            descrizioniPill(finestra, 0, &trovate)
        }
        if let prima = trovate.first {
            print(prima)
            exit(0)
        }
        usleep(150_000)
    }
    print("la pill non si descrive: non è a schermo, o la pagina non ha ancora detto niente")
    exit(5)
}

// --- La finestra principale -------------------------------------------------

let limite = Int(argomenti.first ?? "") ?? 400
let daPremere: String? = argomenti.count > 1 ? argomenti[1] : nil

let ruoliUtili: Set<String> = [
    "AXStaticText", "AXButton", "AXHeading", "AXLink", "AXTextField", "AXTextArea",
    "AXSecureTextField", "AXSearchField", "AXCheckBox", "AXPopUpButton", "AXRadioButton",
]
let campi: Set<String> = ["AXTextField", "AXTextArea", "AXSecureTextField", "AXSearchField"]

func etichetta(_ elemento: AXUIElement, _ ruolo: String) -> String {
    if !campi.contains(ruolo), let valore = attributo(elemento, kAXValueAttribute) as? String, !valore.isEmpty {
        return valore
    }
    if let titolo = attributo(elemento, kAXTitleAttribute) as? String, !titolo.isEmpty { return titolo }
    if let descrizione = attributo(elemento, kAXDescriptionAttribute) as? String, !descrizione.isEmpty { return descrizione }
    return ""
}

func premi(_ elemento: AXUIElement, _ titolo: String, _ livello: Int) -> Bool {
    if livello > 40 { return false }
    let ruolo = attributo(elemento, kAXRoleAttribute) as? String ?? ""
    if ruolo == "AXButton", etichetta(elemento, ruolo) == titolo {
        return AXUIElementPerformAction(elemento, kAXPressAction as CFString) == .success
    }
    for figlio in figli(elemento) where premi(figlio, titolo, livello + 1) { return true }
    return false
}

var righe = 0
func stampa(_ elemento: AXUIElement, _ livello: Int) {
    if righe >= limite || livello > 40 { return }
    let ruolo = attributo(elemento, kAXRoleAttribute) as? String ?? "?"
    let testo = etichetta(elemento, ruolo)
    if ruoliUtili.contains(ruolo), !(ruolo == "AXStaticText" && testo.isEmpty) {
        righe += 1
        print(String(repeating: " ", count: min(livello, 12)) + ruolo.dropFirst(2) + ": " + String(testo.prefix(100)))
    }
    // Il testo dentro un campo è il suo contenuto: non si scende.
    if ruolo == "AXStaticText" || campi.contains(ruolo) { return }
    for figlio in figli(elemento) { stampa(figlio, livello + 1) }
}

guard let finestre = attributo(radice, kAXWindowsAttribute) as? [AXUIElement] else {
    print("nessuna finestra leggibile")
    exit(4)
}

var trovata = false
for finestra in finestre {
    // La pill è un pannello di sistema, la finestra principale una finestra
    // normale: si distinguono dal sottoruolo, non dal nome, che è lo stesso.
    guard (attributo(finestra, kAXSubroleAttribute) as? String) == "AXStandardWindow" else { continue }
    trovata = true
    if let titolo = daPremere {
        print("premuto \"\(titolo)\": \(premi(finestra, titolo, 0) ? "sì" : "non trovato")")
        usleep(700_000)
    }
    stampa(finestra, 0)
}
if !trovata {
    print("la finestra principale non è aperta: si apre dal menu nella barra dei menu")
    exit(5)
}
