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

        // Skip YAML frontmatter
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
        // Convert [[target|alias]] and [[target]] into custom blossom-wiki:// links before AttributedString parsing.
        let transformed = replaceWikilinks(in: text)
        var attributed = (try? AttributedString(
            markdown: transformed,
            options: .init(interpretedSyntax: .inlineOnlyPreservingWhitespace)
        )) ?? AttributedString(text)

        for run in attributed.runs {
            if let url = run.link {
                if url.scheme == "blossom-wiki" {
                    attributed[run.range].foregroundColor = theme.blush
                    attributed[run.range].font = .body.weight(.medium)
                } else {
                    attributed[run.range].foregroundColor = theme.rose
                    attributed[run.range].underlineStyle = .single
                }
            }
            if run.inlinePresentationIntent?.contains(.code) == true {
                attributed[run.range].font = .system(.callout, design: .monospaced)
                attributed[run.range].backgroundColor = theme.slate
            }
        }
        return attributed
    }

    /// Replaces wikilinks outside inline code spans only; `` `[[x]]` `` stays literal text.
    static func replaceWikilinks(in input: String) -> String {
        guard input.contains("`") else { return replaceWikilinksInPlainText(input) }
        let segments = input.components(separatedBy: "`")
        return segments.enumerated()
            .map { index, segment in index.isMultiple(of: 2) ? replaceWikilinksInPlainText(segment) : segment }
            .joined(separator: "`")
    }

    private static func replaceWikilinksInPlainText(_ input: String) -> String {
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
            Text(MarkdownParser.attributedInline(text, theme: theme))
                .font(headingFont(level))
                .foregroundStyle(level <= 2 ? theme.blush : theme.ink)
                .padding(.top, 4)

        case .paragraph(let text):
            Text(MarkdownParser.attributedInline(text, theme: theme))
                .font(.body)
                .foregroundStyle(theme.ink)

        case .item(let indent, let marker, let text):
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Text(marker)
                    .foregroundStyle(theme.rose)
                    .frame(minWidth: 20, alignment: .leading)
                Text(MarkdownParser.attributedInline(text, theme: theme))
                    .foregroundStyle(theme.ink)
            }
            .padding(.leading, CGFloat(indent) * 16)

        case .quote(let text):
            HStack(spacing: 10) {
                Rectangle()
                    .fill(theme.rose)
                    .frame(width: 3)
                Text(MarkdownParser.attributedInline(text, theme: theme))
                    .italic()
                    .foregroundStyle(theme.muted)
            }

        case .code(let text):
            ScrollView(.horizontal, showsIndicators: false) {
                Text(text)
                    .font(.system(.callout, design: .monospaced))
                    .foregroundStyle(theme.ink)
                    .padding(12)
                    .frame(maxWidth: .infinity, alignment: .leading)
            }
            .background(theme.slate, in: RoundedRectangle(cornerRadius: 8))

        case .rule:
            Divider().overlay(theme.line).padding(.vertical, 4)
        }
    }

    private func headingFont(_ level: Int) -> Font {
        switch level {
        case 1: return .title2.weight(.semibold)
        case 2: return .title3.weight(.semibold)
        case 3: return .headline
        default: return .subheadline.weight(.semibold)
        }
    }
}
