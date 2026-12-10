import SwiftUI

enum MarkdownBlock: Equatable {
    case heading(level: Int, text: String)
    case paragraph(String)
    case item(indent: Int, marker: String, text: String)
    case quote(String)
    case code(String)
    case rule
}

enum MarkdownParser {
    static func parse(_ source: String) -> [MarkdownBlock] {
        var lines = source
            .replacingOccurrences(of: "\r\n", with: "\n")
            .split(separator: "\n", omittingEmptySubsequences: false)
            .map(String.init)

        if lines.first?.trimmingCharacters(in: .whitespaces) == "---",
           let endIndex = lines.dropFirst().firstIndex(where: { $0.trimmingCharacters(in: .whitespaces) == "---" }) {
            lines = Array(lines.dropFirst(endIndex + 1))
        }

        var blocks: [MarkdownBlock] = []
        var paragraphLines: [String] = []

        func flushParagraph() {
            let joined = paragraphLines.joined(separator: "\n").trimmingCharacters(in: .whitespacesAndNewlines)
            if !joined.isEmpty {
                blocks.append(.paragraph(joined))
            }
            paragraphLines.removeAll(keepingCapacity: true)
        }

        var i = 0
        while i < lines.count {
            let line = lines[i]
            let trimmedLeft = line.drop(while: { $0 == " " || $0 == "\t" })
            if trimmedLeft.hasPrefix("```") {
                flushParagraph()
                var codeLines: [String] = []
                i += 1
                while i < lines.count {
                    let codeTrimmed = lines[i].drop(while: { $0 == " " || $0 == "\t" })
                    if codeTrimmed.hasPrefix("```") {
                        break
                    }
                    codeLines.append(lines[i])
                    i += 1
                }
                blocks.append(.code(codeLines.joined(separator: "\n")))
                i += 1
                continue
            }

            if line.trimmingCharacters(in: .whitespaces).isEmpty {
                flushParagraph()
            } else if isHorizontalRule(line) {
                flushParagraph()
                blocks.append(.rule)
            } else if let (level, text) = parseHeading(line) {
                flushParagraph()
                blocks.append(.heading(level: level, text: text))
            } else if let item = parseBullet(line) ?? parseOrdered(line) {
                flushParagraph()
                blocks.append(item)
            } else if let quoteText = parseQuote(line) {
                flushParagraph()
                blocks.append(.quote(quoteText))
            } else {
                paragraphLines.append(line)
            }
            i += 1
        }
        flushParagraph()
        return blocks
    }

    private static func isHorizontalRule(_ line: String) -> Bool {
        let stripped = line.replacingOccurrences(of: " ", with: "")
        guard stripped.count >= 3, let first = stripped.first, first == "-" || first == "*" || first == "_" else {
            return false
        }
        return stripped.allSatisfy { $0 == first }
    }

    private static func parseHeading(_ line: String) -> (Int, String)? {
        let hashes = line.prefix(while: { $0 == "#" })
        guard (1...6).contains(hashes.count) else { return nil }
        let rest = line.dropFirst(hashes.count)
        guard rest.first == " " || rest.first == "\t" else { return nil }
        let text = rest.trimmingCharacters(in: CharacterSet(charactersIn: " #\t"))
        return (hashes.count, text)
    }

    private static func parseBullet(_ line: String) -> MarkdownBlock? {
        let indentSpaces = line.prefix(while: { $0 == " " }).count
        let rest = String(line.dropFirst(indentSpaces))
        guard rest.count >= 2,
              let bulletChar = rest.first,
              bulletChar == "-" || bulletChar == "*" || bulletChar == "+",
              rest.dropFirst().first == " " else {
            return nil
        }
        var content = String(rest.dropFirst(2))
        var marker = "•"
        if content.hasPrefix("[ ] ") {
            marker = "☐"
            content = String(content.dropFirst(4))
        } else if content.hasPrefix("[x] ") || content.hasPrefix("[X] ") {
            marker = "☑"
            content = String(content.dropFirst(4))
        }
        return .item(indent: indentSpaces / 2, marker: marker, text: content)
    }

    private static func parseOrdered(_ line: String) -> MarkdownBlock? {
        let indentSpaces = line.prefix(while: { $0 == " " }).count
        let rest = String(line.dropFirst(indentSpaces))
        let digits = rest.prefix(while: { $0.isNumber })
        guard !digits.isEmpty else { return nil }
        let afterDigits = rest.dropFirst(digits.count)
        guard let sep = afterDigits.first, sep == "." || sep == ")", afterDigits.dropFirst().first == " " else {
            return nil
        }
        return .item(indent: indentSpaces / 2, marker: "\(digits).", text: String(afterDigits.dropFirst(2)))
    }

    private static func parseQuote(_ line: String) -> String? {
        guard line.hasPrefix(">") else { return nil }
        let after = line.dropFirst()
        return after.first == " " ? String(after.dropFirst()) : String(after)
    }

    @MainActor
    static func attributedInline(_ text: String, theme: BlossomTheme) -> AttributedString {
        let transformed = replaceWikilinks(in: text)
        var attributed = (try? AttributedString(
            markdown: transformed,
            options: .init(interpretedSyntax: .inlineOnlyPreservingWhitespace)
        )) ?? AttributedString(text)

        for run in attributed.runs {
            if let url = run.link {
                if url.scheme == "blossom-wiki" {
                    attributed[run.range].foregroundColor = theme.note
                    attributed[run.range].font = .system(.body, design: .monospaced).weight(.medium)
                } else {
                    attributed[run.range].foregroundColor = theme.focus
                    attributed[run.range].underlineStyle = .single
                }
            }
            if run.inlinePresentationIntent?.contains(.code) == true {
                attributed[run.range].font = .system(.callout, design: .monospaced)
                attributed[run.range].foregroundColor = theme.meta
                attributed[run.range].backgroundColor = theme.surface
            }
        }
        return attributed
    }

    private static func replaceWikilinks(in input: String) -> String {
        guard let regex = try? NSRegularExpression(pattern: #"\[\[([^\]|]+)(?:\|([^\]]+))?\]\]"#) else {
            return input
        }
        let ns = input as NSString
        let matches = regex.matches(in: input, range: NSRange(location: 0, length: ns.length))
        guard !matches.isEmpty else { return input }

        let result = NSMutableString(string: input)
        for match in matches.reversed() {
            let target = ns.substring(with: match.range(at: 1)).trimmingCharacters(in: .whitespacesAndNewlines)
            let alias = match.range(at: 2).location != NSNotFound
                ? ns.substring(with: match.range(at: 2))
                : target
            let encoded = target.addingPercentEncoding(withAllowedCharacters: .urlQueryAllowed) ?? target
            let replacement = "[\(alias)](blossom-wiki://note?target=\(encoded))"
            result.replaceCharacters(in: match.range, with: replacement)
        }
        return result as String
    }
}

struct MarkdownView: View {
    let source: String
    let onWikiTap: (String) -> Void
    @Environment(BlossomTheme.self) private var theme
    @Environment(\.openURL) private var openURL

    var body: some View {
        let blocks = MarkdownParser.parse(source)
        VStack(alignment: .leading, spacing: 10) {
            ForEach(Array(blocks.enumerated()), id: \.offset) { _, block in
                blockView(block)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .environment(\.openURL, OpenURLAction { url in
            if url.scheme == "blossom-wiki",
               let comps = URLComponents(url: url, resolvingAgainstBaseURL: false),
               let target = comps.queryItems?.first(where: { $0.name == "target" })?.value {
                onWikiTap(target)
                return .handled
            }
            openURL(url)
            return .handled
        })
    }

    @ViewBuilder
    private func blockView(_ block: MarkdownBlock) -> some View {
        switch block {
        case .heading(let level, let text):
            Text(MarkdownParser.attributedInline(level <= 2 ? text.uppercased() : text, theme: theme))
                .font(headingFont(level))
                .foregroundStyle(level == 3 ? theme.focus : theme.ink)
                .padding(.top, 6)

        case .paragraph(let text):
            Text(MarkdownParser.attributedInline(text, theme: theme))
                .font(.system(size: 13.5, design: .monospaced))
                .foregroundStyle(theme.ink)

        case .item(let indent, let marker, let text):
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Text(marker)
                    .font(.system(size: 13.5, weight: .bold, design: .monospaced))
                    .foregroundStyle(theme.focus)
                    .frame(minWidth: 20, alignment: .leading)
                Text(MarkdownParser.attributedInline(text, theme: theme))
                    .font(.system(size: 13.5, design: .monospaced))
                    .foregroundStyle(theme.ink)
            }
            .padding(.leading, CGFloat(indent) * 16)

        case .quote(let text):
            HStack(spacing: 10) {
                Rectangle()
                    .fill(theme.focus)
                    .frame(width: 3)
                Text(MarkdownParser.attributedInline(text, theme: theme))
                    .font(.system(size: 13.5, design: .monospaced))
                    .italic()
                    .foregroundStyle(theme.inkDim)
            }

        case .code(let text):
            ScrollView(.horizontal, showsIndicators: false) {
                Text(text)
                    .font(.system(size: 12.5, design: .monospaced))
                    .foregroundStyle(theme.ink)
                    .padding(12)
                    .frame(maxWidth: .infinity, alignment: .leading)
            }
            .background(theme.surface)
            .overlay(Rectangle().stroke(theme.borderHi, lineWidth: 1))

        case .rule:
            Rectangle()
                .fill(theme.border)
                .frame(height: 1)
                .padding(.vertical, 4)
        }
    }

    private func headingFont(_ level: Int) -> Font {
        switch level {
        case 1: return .system(size: 18, weight: .bold, design: .monospaced)
        case 2: return .system(size: 15.5, weight: .bold, design: .monospaced)
        case 3: return .system(size: 14, weight: .bold, design: .monospaced)
        default: return .system(size: 13, weight: .bold, design: .monospaced)
        }
    }
}
