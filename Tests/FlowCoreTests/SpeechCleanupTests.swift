import XCTest
@testable import FlowCore

final class SpeechCleanupTests: XCTestCase {
    func testCaseRepetitionAndLongSounds() {
        XCTAssertEqual(SpeechCleanup.removingFillers(from: "Uh uh mmm eh add the button."), "Add the button.")
        XCTAssertEqual(SpeechCleanup.removingFillers(from: "UM, uhhh, uhm, errrm… please, ah, use blue."), "Please use blue.")
        XCTAssertEqual(SpeechCleanup.removingFillers(from: "Er, hmm, ummm, eeh, ehm, mmmm."), "")
        XCTAssertEqual(SpeechCleanup.removingFillers(from: "Uh, um.\nEh.").trimmingCharacters(in: .whitespacesAndNewlines), "")
    }

    func testPunctuationAroundPauses() {
        let cases = [
            "I, um, want the, uh, blue one.": "I want the blue one.",
            "Can we, um... add it, eh?": "Can we add it?",
            "Yes. Uh, do it.": "Yes. Do it.",
            "Please — um — send it, uh.": "Please send it.",
            "Um, iPhone and, ah, eBay.": "iPhone and eBay.",
            "First, uh, idea.\n\nHmm, second idea.": "First idea.\n\nSecond idea.",
            "Uh, café ☕️, um, déjà vu.": "Café ☕️ déjà vu."
        ]
        for (input, expected) in cases {
            let result = SpeechCleanup.removingFillers(from: input)
            XCTAssertEqual(result, expected, input)
            XCTAssertEqual(SpeechCleanup.removingFillers(from: result), result)
        }
    }

    func testMeaningfulWordsAndLiteralsSurvive() {
        for input in [
            "Uh-huh, uh-oh, uh-uh, mm-hmm, mm hmm and uh huh.",
            "I like, you know, the summer theme. Really, really like it.",
            "Use 5 mm, 20 um, 10 Ah and ER in the table.",
            "Keep “uh”, 'um', `mmm`, um_format, eh42 and https://example.com/uh.",
            "Leave  extra   spaces.\nAnd paragraph breaks."
        ] {
            XCTAssertEqual(SpeechCleanup.removingFillers(from: input), input)
        }
    }
}
