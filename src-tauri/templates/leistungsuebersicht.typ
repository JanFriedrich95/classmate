// Leistungsübersicht — PDF-Export-Template der Leistungs-Detailansicht (/assessments/[id]).
//
// Dieses Template wird nicht direkt kompiliert: commands/exam_export.rs stellt eine
// generierte Daten-Präambel (alle #let-Werte unten) voran und kompiliert das Ergebnis
// in-process via Typst (include_str! + Präambel, eingebettete Inter-Fonts). Alle Zahlen
// kommen live aus der DB — keine hartkodierten Werte in diesem File.
//
// Vertrag — die Präambel muss definieren:
//   titel, untertitel, exportiert_am, schema_name : string
//   mit_farbe   : bool   (Farb-Toggle; false -> notenfarben = alle ink)
//   mit_punkten : bool   (true, wenn die Leistung Aufgaben hat)
//   maxp        : array von zahlen (max_points je Aufgabe; leer ohne Aufgaben)
//   total       : zahl   (Summe der maxp)
//   n, n_mit    : int    (Klassenliste / Mitgeschriebene)
//   schueler    : array von (name: string, punkte: array von zahl|none,
//                             summe: zahl|none, pct: zahl|none,
//                             note_idx: int|none, note_label: string)
//   notenwerte  : array von zahlen (alle darstellbaren Schema-Werte, beste zuerst — Achse)
//   notenlabels : array von strings (Anzeige-Label je notenwerte, formatSchemeValue)
//   notenfarben : array von farben  (je notenwerte, aus dem Schema abgeleitet)
//   spiegel     : array von int     (Anzahl Mitgeschriebene je notenwerte)
//   schwellen   : array von (farb_idx: int, label: string, intervall: string, ab: string)
//                             — Notenschlüssel-Zeilen, beste Note zuerst; intervall/ab aus den
//                               effektiven Schema-Schwellen (min_percent) berechnet
//   loesung     : array von int|none (Lösungsquote je Aufgabe in %, kaufmännisch gerundet)
//   kpi_avg, kpi_median, kpi_std, kpi_pass, kpi_mit : strings ("–" wenn nicht berechenbar)
//   oe_aufgaben : array von strings (Ø je Aufgabe), oe_sum, oe_pct, oe_note : strings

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

#set document(title: titel, date: none)
#set page(paper: "a4", margin: (x: 16mm, y: 14mm), footer: context text(8pt, grau)[
  Exportiert am #exportiert_am #h(1fr) Seite #counter(page).display("1 / 1", both: true)])
#set text(font: "Inter", size: 9pt, lang: "de", fill: ink)
#set table(stroke: (x, y) => (bottom: 0.5pt + linie), inset: (x: 5pt, y: 5pt), align: center + horizon)
#show table.cell: set block(breakable: false)
#let h2(t) = block(above: 16pt, below: 8pt, text(11.5pt, weight: "bold", t))

#text(19pt, weight: "bold")[#titel]
#v(-8pt)
#text(grau)[#untertitel]
#line(length: 100%, stroke: 1.5pt + violett)

#let kpi(wert, label) = block(width: 100%, inset: 8pt, radius: 4pt, fill: rgb("#f5f3ff"))[
  #text(15pt, weight: "bold", wert) \ #text(7.5pt, grau, label)]
#grid(columns: (1fr,)*5, gutter: 6pt,
  kpi(kpi_avg, [Notendurchschnitt]), kpi(kpi_median, [Median]), kpi(kpi_std, [Standardabweichung]),
  kpi(kpi_pass, [Bestehensquote]), kpi(kpi_mit, [Mitgeschrieben]))

// Eine Raster-Zeile als Array von Zellen (Name, je Aufgabe Punkte, Summe, %, Note).
#let raster_zeile = ((name, punkte, summe, pct, note_idx, note_label)) => {
  let row = (align(left, name),)
  for (x, m) in punkte.zip(maxp) {
    row.push(if x == none [–]
      else if x > m [#de(calc.round(x, digits: 4))#super[\*]]
      else [#de(calc.round(x, digits: 4))])
  }
  row.push(if summe == none [–] else [#de(calc.round(summe, digits: 4))])
  row.push(if pct == none [–] else [#de(calc.round(pct, digits: 1))])
  row.push(if note_idx == none [–] else [#text(notenfarben.at(note_idx), weight: "bold")[#note_label]])
  row
}

// Nur Name + Note (Direktnoten ohne Aufgaben).
#let noten_zeile = ((name, punkte, summe, pct, note_idx, note_label)) => {
  (align(left, name),
   if note_idx == none [–] else [#text(notenfarben.at(note_idx), weight: "bold")[#note_label]])
}

#let spiegel_block = [
  #h2[Notenspiegel]
  #grid(columns: (1fr,)*notenwerte.len(), align: center + bottom, row-gutter: 4pt,
    ..notenwerte.enumerate().map(((i, v)) => {
      let a = spiegel.at(i)
      stack(spacing: 3pt, if a > 0 { text(7.5pt, str(a)) },
        rect(width: 70%, height: if a > 0 { a * 24pt } else { 1pt },
          fill: if a > 0 { notenfarben.at(i) } else { linie }))
    }),
    ..notenwerte.enumerate().map(((i, v)) => text(7.5pt, grau, notenlabels.at(i))))
]

#let loesung_block = [
  #h2[Lösungsquote je Aufgabe]
  #for (i, m) in maxp.enumerate() {
    let q = loesung.at(i)
    grid(columns: (38pt, 1fr, 30pt), align: horizon, column-gutter: 5pt,
      [Aufg. #(i+1)],
      box(width: 100%, height: 7pt, fill: linie,
        place(left, rect(width: if q == none { 0% } else { calc.min(q, 100) * 1% }, height: 7pt, fill: violett))),
      align(right)[#if q == none [–] else [#q ~%]])
    v(-2pt)
  }
]

// Notenspiegel und Lösungsquote brechen nie um (ein Block); bei Direktnoten ohne
// Aufgaben steht der Notenspiegel allein in voller Breite.
#block(breakable: false)[
  #if mit_punkten {
    grid(columns: (1.6fr, 1fr), gutter: 18pt, spiegel_block, loesung_block)
  } else {
    spiegel_block
  }
]

#h2[Punkte-Raster]
#if mit_punkten {
  table(columns: (2.6fr,) + (1fr,)*(maxp.len() + 3),
    table.header([*Schüler/in*],
      ..maxp.enumerate().map(((i, m)) => [*Aufg. #(i+1)* \ #text(7pt, grau)[max. #de(m)]]),
      [*Summe* \ #text(7pt, grau)[max. #de(total)]], [*%*], [*Note*]),
    ..schueler.map(raster_zeile).flatten(),
    align(left)[*Ø*],
    ..oe_aufgaben.map(x => [#x]),
    [#oe_sum], [#oe_pct], [#text(weight: "bold")[#oe_note]])
  text(7.5pt, grau)[\* enthält Bonuspunkte]
} else {
  table(columns: (2.6fr, 1fr),
    table.header([*Schüler/in*], [*Note*]),
    ..schueler.map(noten_zeile).flatten())
}

// Eine Notenschlüssel-Zeile als Zellen-Array (Note, Punkte, ab %).
#let schwellen_zeile = ((farb_idx, label, intervall, ab)) => {
  let row = (text(notenfarben.at(farb_idx), weight: "bold", label),)
  if mit_punkten {
    row.push(intervall)
    row.push(text(grau)[#ab])
  } else {
    row.push(text(grau)[#ab])
  }
  row
}

#block(breakable: false)[
  #h2[Notenschlüssel]
  #text(7.5pt, grau)[Schema „#schema_name“#if mit_punkten [ · erreichbare Punkte: #de(total) P]]
  #if schwellen.len() > 0 {
    let h = calc.ceil(schwellen.len() / 2)
    let schluessel_tabelle = (r) => table(
      columns: if mit_punkten { (1fr, 1.6fr, 1.2fr) } else { (1fr, 1.2fr) },
      inset: 3.5pt,
      table.header([*Note*], ..(if mit_punkten { ([*Punkte*], [*ab*]) } else { ([*ab*],) })),
      ..r.map(schwellen_zeile).flatten())
    grid(columns: (1fr, 1fr), gutter: 18pt,
      schluessel_tabelle(schwellen.slice(0, h)),
      ..(if schwellen.len() > h { (schluessel_tabelle(schwellen.slice(h)),) } else { () }))
  }
]
