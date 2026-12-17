// Klassenübersicht — PDF-Export-Template der Notenübersicht Fach · Klasse (alle
// Leistungen der Klasse als Spalten, Schüler als Zeilen, Endnote je Schüler).
//
// Dieses Template wird nicht direkt kompiliert: commands/class_export.rs stellt eine
// generierte Daten-Präambel (alle #let-Werte unten) voran und kompiliert das Ergebnis
// in-process via Typst (include_str! + Präambel, eingebettete Inter-Fonts). Alle Zahlen
// kommen live aus der DB — keine hartkodierten Werte in diesem File.
//
// Vertrag — die Präambel muss definieren:
//   titel, stand, schuljahr, exportiert_am, schema_name, fussnote : string
//     (stand = Exportdatum TT.MM.JJJJ Europe/Berlin; schuljahr aus dem jüngsten
//      Leistungsdatum, August–Juli; fussnote aus der Schema-Art abgeleitet)
//   leistungen : array von (titel: string, kopf: string, hat_punkte: bool, max: zahl|none)
//     — titel = Leistungstitel bzw. Art (Fallback); kopf = vorbelegte Kopfzeile
//       (Datum · Gewichtung, bei Punktesystem zusätzlich „max. X P“, sonst die Art);
//       hat_punkte/max nur bei Leistungen mit Punktesystem (max = Summe Aufgaben-Maxima)
//   schueler : array von (name: string,
//                         zellen: array von (note: string|none, pct: string|none, level: int),
//                         end: string|none, end_level: int)
//     — note = formatSchemeValue der erfassten Note (none = leere Zelle); pct nur bei
//       Punktesystem („83,3 %“); level = Farbstufen-Index in stufenfarben (0..5);
//       end = Endnote ungerundet mit zwei Dezimalstellen (Komma), end_level nach der auf
//       das Schema-Raster gerundeten App-Note; beides none ohne berechenbare Endnote
//   notenwerte  : array von zahlen (alle Schema-Werte, beste zuerst — Achse)
//   notenlabels : array von strings (formatSchemeValue je notenwerte)
//   notenfarben : array von farben  (je notenwerte, Farbstufe aus dem Schema)
//   stufenfarben: array von 6 farben (Farbstufen g0..g5; ohne Farb-Toggle alles ink)
//   spiegel     : array von int     (Anzahl Schüler je notenwerte, gerundete App-Note)
//   kpi_avg, kpi_median, kpi_leist, kpi_n, kpi_pass : strings („–“ wenn nicht berechenbar)
//   oe_zellen   : array von strings (Ø je Leistung über die vorhandenen Noten)
//   oe_end      : string           (Ø der Endnoten, identisch zu kpi_avg)

#let violett = rgb("#6d28d9")
#let grau = rgb("#6b7280")
#let linie = rgb("#e5e7eb")

#set document(title: titel, date: none)
#set page(paper: "a4", margin: (x: 16mm, y: 14mm), footer: context text(8pt, grau)[
  Exportiert am #exportiert_am #h(1fr) Seite #counter(page).display("1 / 1", both: true)])
#set text(font: "Inter", size: 9pt, lang: "de")
#set table(stroke: (x, y) => (bottom: 0.5pt + linie), inset: 6pt, align: center + horizon)
#show table.cell: set block(breakable: false)
#let h2(t) = block(above: 16pt, below: 8pt, text(11.5pt, weight: "bold", t))
#let kpi(wert, label) = block(width: 100%, inset: 8pt, radius: 4pt, fill: rgb("#f5f3ff"))[
  #text(15pt, weight: "bold", wert) \ #text(7.5pt, grau, label)]

#text(19pt, weight: "bold")[#titel]
#v(-8pt)
#text(grau)[Stand #stand · Schuljahr #schuljahr]
#line(length: 100%, stroke: 1.5pt + violett)

#grid(columns: (1fr,)*5, gutter: 6pt,
  kpi(kpi_avg, [Klassendurchschnitt]), kpi(kpi_median, [Median]),
  kpi(kpi_leist, [Leistungen]), kpi(kpi_n, [Schüler/innen]), kpi(kpi_pass, [Bestehensquote]))

#h2[Notenmatrix]
#table(columns: (2.2fr,) + (1fr,)*leistungen.len() + (1fr,),
  fill: (x, y) => if x == leistungen.len() + 1 { rgb("#f5f3ff") },
  table.header([*Schüler/in*],
    ..leistungen.map(l => [*#l.titel* \ #text(7pt, grau)[#l.kopf]]),
    [*Endnote* \ #text(7pt, grau)[voraussichtlich]]),
  ..schueler.map(s => {
    let row = (align(left, s.name),)
    for (z, l) in s.zellen.zip(leistungen) {
      if z.note == none {
        row.push([])
      } else {
        // Prozentzeile nur bei Leistungen mit Punktesystem (Code-Modus, kein #if im Content).
        let pct_zeile = if l.hat_punkte and z.pct != none {
          [#linebreak()#text(7pt, grau)[#z.pct]]
        } else {
          []
        }
        row.push([#text(11pt, stufenfarben.at(z.level), weight: "bold")[#z.note]#pct_zeile])
      }
    }
    row.push(if s.end == none { text(grau)[–] }
      else { text(12pt, stufenfarben.at(s.end_level), weight: "bold")[#s.end] })
    row
  }).flatten(),
  align(left)[*Ø Klasse*],
  ..oe_zellen.map(x => [*#x*]),
  [*#oe_end*])
#text(7.5pt, grau)[#fussnote]

#h2[Verteilung der voraussichtlichen Endnoten]
#grid(columns: (1fr,)*notenwerte.len(), align: center + bottom, row-gutter: 4pt,
  ..notenwerte.enumerate().map(((i, v)) => {
    let a = spiegel.at(i)
    stack(spacing: 3pt, if a > 0 { text(7.5pt, str(a)) },
      rect(width: 60%, height: if a > 0 { a * 20pt } else { 1pt },
        fill: if a > 0 { notenfarben.at(i) } else { linie }))
  }),
  ..notenwerte.enumerate().map(((i, v)) => text(7.5pt, grau, notenlabels.at(i))))
