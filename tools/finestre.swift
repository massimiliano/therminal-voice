// Elenca le finestre dell'app che il window server considera davvero a schermo.
//
// Serve alle prove per distinguere "l'app crede di aver mostrato la pill" da
// "la pill si vede". La differenza non e accademica: il guasto piu difficile da
// diagnosticare di questo progetto era esattamente una finestra che risultava
// mostrata all'applicazione e restava invisibile all'utente.
//
// Compilare con:  swiftc -O finestre.swift -o winck

import CoreGraphics
import Foundation

let opzioni: CGWindowListOption = [.optionOnScreenOnly, .excludeDesktopElements]

guard let finestre = CGWindowListCopyWindowInfo(opzioni, kCGNullWindowID) as? [[String: Any]] else {
    FileHandle.standardError.write("elenco finestre non disponibile\n".data(using: .utf8)!)
    exit(2)
}

for finestra in finestre {
    let owner = finestra[kCGWindowOwnerName as String] as? String ?? "?"
    guard owner.lowercased().contains("therminal") else { continue }

    let nome = finestra[kCGWindowName as String] as? String ?? ""
    let livello = finestra[kCGWindowLayer as String] as? Int ?? -999
    let alpha = finestra[kCGWindowAlpha as String] as? Double ?? -1
    let bounds = finestra[kCGWindowBounds as String] as? [String: Any] ?? [:]

    print("owner=\(owner) name=\"\(nome)\" layer=\(livello) alpha=\(alpha) bounds=\(bounds)")
}

print("-- fine elenco --")
