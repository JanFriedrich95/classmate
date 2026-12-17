// Leistungsstand Schüler — PDF-Export-Template der Schüler-Score-Seite (export_score_pdf,
// Variante „student“, src-tauri/src/commands/score_export.rs).
//
// Dieses Template wird nicht direkt kompiliert: commands/score_export.rs stellt eine
// generierte Daten-Präambel (alle #let-Werte unten) voran und kompiliert das Ergebnis
// in-process via Typst (include_str! + Präambel, eingebettete Inter-Fonts). Alle Zahlen
// kommen live aus der DB — keine hartkodierten Werte in diesem File.
//
// Vertrag — die Präambel muss definieren:
//   titel, schueler_name, fach, klasse, schuljahr, stand, exportiert_am : string
//     (stand = Exportdatum TT.MM.JJJJ Europe/Berlin; schuljahr aus dem jüngsten
//      Leistungsdatum abgeleitet, Term-Logik August–Juli; exportiert_am = voller
//      Export-Zeitstempel „TT.MM.JJJJ, HH:MM Uhr“ für den Footer)
//   endnote : zahl|none          — voraussichtlicher gewichteter Schnitt über alle
//                                  Leistungen (App-Logik weighted_average, ungerundet)
//   endnote_gerundet : zahl|none  — endnote auf das Schema-Raster gerundet (App-Rundung
//                                  round_to_step; Basis der Farbzuweisung der Endnote-Karte)
//   endnote_anzeige : string     — endnote ungerundet mit zwei Dezimalstellen (Komma)
//   mit_farbe : bool             — Farb-Toggle; false -> notenfarben = alle ink
//   schema_min, schema_max, schema_step : zahl — Schema-Raster der Klasse (für farbe(n))
//   notenwerte  : array von zahlen (alle Schema-Werte, aufsteigend ab schema_min)
//   notenfarben : array von farben  (je notenwerte, aus dem Schema abgeleitet)
//   leistungen : array von (titel: string, datum: string, gew: zahl, gew_anteil: int,
//                           note: zahl, note_label: string, kommentar: string,
//                           hat_punkte: bool, punkte_sum: zahl|none, max_sum: zahl|none,
//                           pct: zahl|none, aufgaben: array von (x: zahl|none, max: zahl))
//     — nur Leistungen, in denen der Schüler eine Note hat; hat_punkte nur bei
//       Punktesystem; aufgaben/punkte_sum/max_sum/pct nur bei Punktesystem
//   allgemein   : string          — Schüler-Kommentar; "" -> Abschnitt entfällt
//   einzelnoten : array von (datum: string, titel: string, note: zahl, note_label: string)
//     — leer -> Abschnitt entfällt

#let violett = rgb("#6d28d9")
#let grau = rgb("#6b7280")
#let linie = rgb("#e5e7eb")
#let ink = rgb("#171717")

// Deutsche Dezimaldarstellung (Komma, ohne überflüssige Nullen) — gespiegelt zu fmt_num_de.
#let de(x) = {
  let s = str(x).replace(".", ",")
  if s.contains(",") {
    s.replace(regex("0+$"), "").replace(regex(",$"), "")
  } else {
    s
  }
}

// Farbe einer Note — NICHT fix über n < 2.5 / < 4.5, sondern aus dem Grading-Schema der
// Klasse des Schülers abgeleitet, konsistent mit der App-Notenberechnung: Der Wert wird
// auf [schema_min, schema_max] geclampt und auf das Schema-Raster gesnappt (Spiegel der
// App-Rundung round_to_step: round(v / step) * step); die Farbe des Rasterwerts kommt aus
// notenfarben (je Schema-Wert via color_level, gespiegelt zu SCORE_COLOR_LEVELS).
// Gilt für die Endnote-Karte (hier mit der App-gerundeten Note endnote_gerundet), die
// Noten je Leistung und die Einzelnoten.
#let farbe(n) = if n == none or not mit_farbe { ink } else {
  let g = calc.min(calc.max(n, schema_min), schema_max)
  let i = int(calc.round((g - schema_min) / schema_step))
  notenfarben.at(calc.min(calc.max(i, 0), notenwerte.len() - 1))
}

#set document(title: titel, date: none)
#set page(paper: "a4", margin: (x: 16mm, y: 14mm), footer: context text(8pt, grau)[
  Exportiert am #exportiert_am #h(1fr) Seite #counter(page).display("1 / 1", both: true)])
#set text(font: "Inter", size: 9pt, lang: "de", fill: ink)
#let h2(t) = block(above: 18pt, below: 8pt, text(11.5pt, weight: "bold", t))

#text(19pt, weight: "bold")[#schueler_name]
#v(-8pt)
#text(grau)[Leistungsstand #fach · Klasse #klasse · Schuljahr #schuljahr · Stand #stand]
#line(length: 100%, stroke: 1.5pt + violett)

// Endnote-Karte: voraussichtlicher gewichteter Schnitt über alle Leistungen
// (App-Logik weighted_average). Große Anzeige ungerundet mit zwei Dezimalstellen (Komma);
// Farbzuweisung nach der auf das Schema-Raster gerundeten Note (App-Rundung
// round_to_step = endnote_gerundet, kein typst-round).
#block(width: 100%, inset: 12pt, radius: 4pt, fill: rgb("#f5f3ff"))[
  #grid(columns: (auto, 1fr), column-gutter: 14pt, align: horizon,
    if endnote == none { text(28pt, grau, weight: "bold")[–] }
    else { text(28pt, farbe(endnote_gerundet), weight: "bold")[#endnote_anzeige] },
    [*Voraussichtliche Endnote* \
     #text(grau)[#if endnote == none { [Noch keine Noten erfasst.] } else { [Zwischenstand aus #leistungen.len() Leistung(en), keine Zeugnisnote] }]])
]

#if allgemein != "" {
  h2[Allgemeiner Kommentar]
  block(width: 100%, inset: (left: 10pt, y: 4pt), stroke: (left: 2pt + violett), allgemein)
}

#h2[Leistungen]
#for l in leistungen {
  // Ein Block je Leistung; breakable: false, solange der Block auf eine Seite passt —
  // bei vielen Leistungen bricht sauber auf Folgeseiten um (Block als Ganzes).
  block(width: 100%, stroke: 0.5pt + linie, radius: 4pt, inset: 10pt, breakable: false)[
    #grid(columns: (1fr, auto), align: horizon,
      [#text(10.5pt, weight: "bold", l.titel) \
        #text(grau)[#l.datum · Gewichtung #de(l.gew) (#l.gew_anteil %)#if l.hat_punkte and l.punkte_sum != none and l.max_sum != none and l.pct != none { [ · #de(l.punkte_sum) / #de(l.max_sum) Punkte · #de(calc.round(l.pct, digits: 1)) %] }]],
      text(18pt, farbe(l.note), weight: "bold")[#l.note_label])
    #if l.hat_punkte {
      line(length: 100%, stroke: 0.5pt + linie)
      // Im Code-Block des #if steht die Schleife ohne führendes #.
      for (i, a) in l.aufgaben.enumerate() {
        let (x, max) = a
        grid(columns: (55pt, 1fr, 40pt), column-gutter: 6pt, align: horizon,
          [Aufgabe #(i+1)],
          box(width: 100%, height: 7pt, fill: linie,
            place(left, rect(width: if x == none { 0% } else { calc.min(x / max, 1) * 100% }, height: 7pt, fill: violett))),
          align(right)[#if x == none { [–] } else { [#de(x)] } / #de(max)])
        v(-3pt)
      }
    }
    #if l.kommentar != "" [#v(4pt) *Kommentar:* #l.kommentar]
  ]
  v(6pt)
}

#if einzelnoten.len() > 0 {
  h2[Einzelnoten]
  table(columns: (auto, 1fr, auto), stroke: (x, y) => (bottom: 0.5pt + linie), inset: (x: 5pt, y: 4pt),
    table.header([*Datum*], [*Typ*], [*Note*]),
    ..einzelnoten.map(((d, t, n, nl)) => (d, t, text(farbe(n), weight: "bold")[#nl])).flatten())
}
