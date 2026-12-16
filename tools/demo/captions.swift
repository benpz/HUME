// Usage: captions <keys.tsv> <width> <outdir>
// Turns the key log film.swift stamped into the strip record.sh stacks under
// the film: one PNG per caption state in <outdir>, and <outdir>/captions.ffconcat,
// which shows each state for as long as it lasts.
//
// A log line is "<seconds>\t<kind>\t<text>". A `start` key begins a token,
// `cont` adds to the last one, and `text` is typed into the buffer: it shows
// nothing and ends the caption. A caption collects tokens while each comes
// within `gap` of the one before, and clears `gap` after its last.
import CoreGraphics
import CoreText
import Foundation
import ImageIO
import UniformTypeIdentifiers

let gap = 1.0
let fontName = "FiraCode-Regular"

func fail(_ message: String) -> Never {
    FileHandle.standardError.write("captions: \(message)\n".data(using: .utf8)!)
    exit(1)
}

guard CommandLine.arguments.count == 4, let width = Int(CommandLine.arguments[2]), width > 0 else {
    fail("usage: captions <keys.tsv> <width> <outdir>")
}
let outdir = URL(fileURLWithPath: CommandLine.arguments[3], isDirectory: true)

// What the strip shows from `at` on: a caption, or nothing.
struct State {
    let at: Double
    let caption: String?
}

func states(of log: String) -> [State] {
    var states: [State] = []
    var tokens: [String] = []
    var last = 0.0
    for line in log.split(separator: "\n", omittingEmptySubsequences: true) {
        let fields = line.split(separator: "\t", maxSplits: 2, omittingEmptySubsequences: false)
        guard fields.count == 3, let at = Double(fields[0]) else { fail("bad log line: \(line)") }
        if !tokens.isEmpty && at - last >= gap {
            states.append(State(at: last + gap, caption: nil))
            tokens = []
        }
        switch fields[1] {
        case "start":
            tokens.append(String(fields[2]))
        case "cont":
            guard !tokens.isEmpty else { fail("a cont line opens no caption at \(at)") }
            tokens[tokens.count - 1] += fields[2]
        case "text":
            if !tokens.isEmpty { states.append(State(at: at, caption: nil)) }
            tokens = []
            continue
        default:
            fail("unknown kind in log line: \(line)")
        }
        states.append(State(at: at, caption: tokens.joined(separator: " ")))
        last = at
    }
    if !tokens.isEmpty { states.append(State(at: last + gap, caption: nil)) }
    return states
}

// Sized from the film's width, so the caption reads like the terminal's text
// at any display scale.
let fontSize = CGFloat(width) / 60
let height = Int(fontSize * 2.2) / 2 * 2
let font = CTFontCreateWithName(fontName as CFString, fontSize, nil)
guard CTFontCopyPostScriptName(font) as String == fontName else { fail("the \(fontName) font is not installed") }

func png(_ caption: String?, to url: URL) {
    let space = CGColorSpace(name: CGColorSpace.sRGB)!
    guard let context = CGContext(
        data: nil, width: width, height: height, bitsPerComponent: 8, bytesPerRow: 0, space: space,
        bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)
    else { fail("cannot draw a \(width)×\(height) image") }
    context.setFillColor(CGColor(red: 0, green: 0, blue: 0, alpha: 1))
    context.fill(CGRect(x: 0, y: 0, width: width, height: height))
    if let caption {
        let text = NSAttributedString(string: caption, attributes: [
            kCTFontAttributeName as NSAttributedString.Key: font,
            kCTForegroundColorAttributeName as NSAttributedString.Key: CGColor(gray: 0.94, alpha: 1),
        ])
        let line = CTLineCreateWithAttributedString(text)
        var ascent: CGFloat = 0
        var descent: CGFloat = 0
        let textWidth = CGFloat(CTLineGetTypographicBounds(line, &ascent, &descent, nil))
        let pad = fontSize * 0.6
        let box = CGRect(
            x: (CGFloat(width) - textWidth) / 2 - pad, y: (CGFloat(height) - ascent - descent) / 2 - pad / 3,
            width: textWidth + 2 * pad, height: ascent + descent + 2 * pad / 3)
        guard box.minX >= 0 else { fail("the caption \"\(caption)\" is wider than the strip") }
        context.setFillColor(CGColor(gray: 0.22, alpha: 1))
        context.addPath(CGPath(roundedRect: box, cornerWidth: fontSize * 0.35, cornerHeight: fontSize * 0.35, transform: nil))
        context.fillPath()
        context.textPosition = CGPoint(x: (CGFloat(width) - textWidth) / 2, y: (CGFloat(height) - ascent - descent) / 2 + descent)
        CTLineDraw(line, context)
    }
    guard let image = context.makeImage(),
        let file = CGImageDestinationCreateWithURL(url as CFURL, UTType.png.identifier as CFString, 1, nil)
    else { fail("cannot write \(url.path)") }
    CGImageDestinationAddImage(file, image, nil)
    guard CGImageDestinationFinalize(file) else { fail("cannot write \(url.path)") }
}

guard let log = try? String(contentsOfFile: CommandLine.arguments[1], encoding: .utf8) else {
    fail("cannot read \(CommandLine.arguments[1])")
}
let shown = states(of: log)

// The concat demuxer reads a duration as how long the file before it shows,
// and ignores the last entry's, so the closing blank is listed twice.
png(nil, to: outdir.appendingPathComponent("blank.png"))
var list = "ffconcat version 1.0\n"
var from = 0.0
var file = "blank.png"
for (index, state) in shown.enumerated() {
    list += "file \(file)\nduration \(String(format: "%.3f", state.at - from))\n"
    if let caption = state.caption {
        file = String(format: "%05d.png", index)
        png(caption, to: outdir.appendingPathComponent(file))
    } else {
        file = "blank.png"
    }
    from = state.at
}
list += "file \(file)\nduration 0.040\nfile \(file)\n"
do {
    try list.write(to: outdir.appendingPathComponent("captions.ffconcat"), atomically: true, encoding: .utf8)
} catch {
    fail("cannot write captions.ffconcat: \(error.localizedDescription)")
}
