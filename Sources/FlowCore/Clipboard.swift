import AppKit

public struct ClipboardSnapshot {
    private let items: [NSPasteboardItem]

    public init(reading board: NSPasteboard) throws {
        let unsafe = FlowError("The clipboard contains protected or unavailable data. Use Copy to replace it manually.")
        let existing = board.pasteboardItems ?? []
        if existing.isEmpty && !(board.types ?? []).isEmpty { throw unsafe }
        var total = 0
        items = try existing.map { source in
            let item = NSPasteboardItem()
            guard !source.types.isEmpty, !source.types.contains(.init("org.nspasteboard.ConcealedType")) else { throw unsafe }
            for type in source.types {
                guard let data = source.data(forType: type) else { throw unsafe }
                total += data.count
                guard total <= 32 * 1024 * 1024, item.setData(data, forType: type) else { throw unsafe }
            }
            return item
        }
    }

    public func restore(to board: NSPasteboard) {
        board.prepareForNewContents(with: .currentHostOnly)
        if !items.isEmpty { board.writeObjects(items) }
    }
}
