import Foundation

/// Local, conservative cleanup for English speech. Match standalone sounds only.
public enum SpeechCleanup {
    public struct NoSpeech: Error, Sendable {}
    public struct OnlyFillers: Error, Sendable {}

    // Preserve quoted literals, compounds (uh-oh, uh-huh), identifiers and acknowledgements.
    private static let sounds = try! NSRegularExpression(pattern: #"""
        (?ix)
        (?: ^ | (?<=[\s,;:!?…—–]) )
        (?:
            (u+h+ \h+ huh | m{2,} \h+ hm+)
          | (?:u+|a+|e+)h+m* | u+m+ | e+r+m* | h+m+ | m{2,} | e+m{2,}
        )
        (?= $ | [\s,;:!?…—–] | \. (?! [\p{L}\p{N}_]) )
        """#)

    public static func removingFillers(from text: String) -> String {
        let matches = sounds.matches(in: text, range: NSRange(text.startIndex..., in: text))
        guard !matches.isEmpty else { return text }
        var result = ""
        var cursor = text.startIndex
        var gaps = [Range<String.Index>]()
        for match in matches {
            // Skip both halves of a spaced acknowledgement ("mm hmm" or "uh huh").
            guard match.range(at: 1).location == NSNotFound, let range = Range(match.range, in: text) else { continue }
            let token = text[range]
            let left = text[..<range.lowerBound]
            // Unit abbreviations after a number and the emergency room are meaningful.
            if token == "ER" || (["mm", "um", "ah"].contains(token.lowercased()) &&
                left.last(where: { !$0.isWhitespace })?.isNumber == true) { continue }
            var start = range.lowerBound
            var end = range.upperBound
            while start > text.startIndex, isPause(text[text.index(before: start)]) {
                start = text.index(before: start)
            }
            while end < text.endIndex, isPause(text[end]) { end = text.index(after: end) }
            if let last = gaps.last, last.upperBound >= start {
                gaps[gaps.count - 1] = last.lowerBound..<end
            } else {
                gaps.append(start..<end)
            }
        }
        for gap in gaps {
            result += text[cursor..<gap.lowerBound]
            cursor = gap.upperBound
            let atStart = result.isEmpty || result.last?.isNewline == true
            let atEnd = cursor == text.endIndex || text[cursor].isNewline
            let punctuation = text[gap].replacingOccurrences(of: "...", with: "").filter { ".!?;:".contains($0) }
            // Keep a sentence boundary, but drop commas and dashes framing a hesitation.
            if !atStart {
                let mark = punctuation.first(where: { "?!".contains($0) }) ?? punctuation.first
                if let mark { result.append(mark) }
                if !atEnd { result.append(" ") }
            }
            if !atEnd && (atStart || punctuation.contains(where: { ".!?".contains($0) })) {
                // Don't change the casing of names like iPhone or eBay.
                let next = text.index(after: cursor)
                if text[cursor].isLowercase && (next == text.endIndex || !text[next].isUppercase) {
                    result += text[cursor].uppercased()
                    cursor = next
                }
            }
        }
        result += text[cursor...]
        return result
    }

    private static func isPause(_ c: Character) -> Bool {
        (c.isWhitespace && !c.isNewline) || ",.…!?;:—–".contains(c)
    }
}
