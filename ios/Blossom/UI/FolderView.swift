import SwiftUI

struct FolderView: View {
    let path: String
    var showBack: Bool = false
    @Binding var toastMessage: String?
    var onOpenCommandPalette: (() -> Void)? = nil

    @Environment(AppContainer.self) private var container
    @Environment(BlossomTheme.self) private var theme
    @Environment(\.dismiss) private var dismiss

    @State private var listing: FolderListing?
    @State private var isLoading = false
    @State private var errorMessage: String?
    @State private var showNewNote = false

    private var displayedListing: FolderListing? {
        listing ?? container.cache.folder(path: path)
    }

    private var titleText: String {
        if path.isEmpty { return L10n.string("folder.root") }
        return path.split(separator: "/").last.map(String.init) ?? path
    }

    var body: some View {
        VStack(spacing: 0) {
            TerminalTopBar(
                title: titleText,
                showBack: showBack,
                onBack: { dismiss() },
                trailing: {
                    HStack(spacing: 6) {
                        if let onOpenCommandPalette {
                            TerminalIconButton(systemName: "magnifyingglass", action: onOpenCommandPalette)
                        }
                        TerminalIconButton(systemName: "plus", role: .focus) {
                            showNewNote = true
                        }
                    }
                }
            )

            Group {
                if let listing = displayedListing {
                    ScrollView {
                        LazyVStack(alignment: .leading, spacing: 14) {
                            if !path.isEmpty {
                                HStack(spacing: 8) {
                                    TerminalBadge(text: "PATH", role: .focus)
                                    Text("/\(path)")
                                        .font(.system(size: 11.5, design: .monospaced))
                                        .foregroundStyle(theme.inkDim)
                                        .lineLimit(1)
                                }
                            }

                            if !listing.folders.isEmpty {
                                VStack(alignment: .leading, spacing: 6) {
                                    TerminalSectionHeader(title: L10n.string("folder.section.folders"))
                                    ForEach(listing.folders) { folder in
                                        NavigationLink(value: BlossomRoute.folder(folder.path)) {
                                            folderRow(folder)
                                        }
                                        .buttonStyle(.plain)
                                    }
                                }
                            }

                            if !listing.notes.isEmpty {
                                VStack(alignment: .leading, spacing: 6) {
                                    TerminalSectionHeader(title: L10n.string("folder.section.notes"))
                                    ForEach(listing.notes) { note in
                                        NavigationLink(value: BlossomRoute.note(note.id)) {
                                            noteRow(note)
                                        }
                                        .buttonStyle(.plain)
                                    }
                                }
                            }

                            if listing.folders.isEmpty && listing.notes.isEmpty {
                                Text(L10n.string("common.empty"))
                                    .font(.system(size: 12.5, design: .monospaced))
                                    .foregroundStyle(theme.inkMuted)
                                    .terminalCard()
                                    .frame(maxWidth: .infinity, alignment: .leading)
                            }
                        }
                        .padding(14)
                    }
                    .background(TerminalDotGridBackground())
                    .refreshable {
                        await reload()
                    }
                } else if let errorMessage {
                    ErrorRetryView(message: errorMessage) {
                        Task { await reload() }
                    }
                    .background(TerminalDotGridBackground())
                } else {
                    ProgressView(L10n.string("common.loading"))
                        .font(.system(size: 12, design: .monospaced))
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                        .background(TerminalDotGridBackground())
                }
            }
        }
        .toolbar(.hidden, for: .navigationBar)
        .sheet(isPresented: $showNewNote) {
            NavigationStack {
                NoteEditorView(
                    mode: .new(defaultFolder: path),
                    toastMessage: $toastMessage,
                    onSaved: { _ in
                        container.cache.invalidateAllFolders()
                        Task { await reload() }
                    }
                )
            }
        }
        .task(id: path) {
            await reload()
        }
    }

    private func folderRow(_ folder: FolderEntry) -> some View {
        let name = folder.path.split(separator: "/").last.map(String.init) ?? folder.path
        return HStack(spacing: 12) {
            Image(systemName: "folder.fill")
                .font(.system(size: 14))
                .foregroundStyle(theme.focus)
            Text(name)
                .font(.system(size: 13.5, weight: .semibold, design: .monospaced))
                .foregroundStyle(theme.ink)
                .lineLimit(1)
            Spacer()
            TerminalBadge(text: L10n.format("folder.notes_count", folder.notesTotal), role: .neutral)
            Image(systemName: "chevron.right")
                .font(.system(size: 11, weight: .bold))
                .foregroundStyle(theme.inkMuted)
        }
        .terminalCard()
    }

    private func noteRow(_ note: NoteSummary) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 10) {
                Image(systemName: "doc.text")
                    .font(.system(size: 13))
                    .foregroundStyle(theme.note)
                Text(note.title)
                    .font(.system(size: 13.5, weight: .medium, design: .monospaced))
                    .foregroundStyle(theme.ink)
                    .lineLimit(1)
                Spacer()
                let rel = BlossomFormatters.relativeTime(fromMs: note.updatedAt)
                if !rel.isEmpty {
                    Text(rel)
                        .font(.system(size: 10.5, design: .monospaced))
                        .foregroundStyle(theme.inkMuted)
                }
            }

            if !note.tags.isEmpty {
                FlowLayout(spacing: 4) {
                    ForEach(note.tags, id: \.self) { tag in
                        TerminalBadge(text: "#\(tag)", role: .meta)
                    }
                }
            }
        }
        .terminalCard()
    }

    private func reload() async {
        guard !isLoading else { return }
        if let cached = container.cache.folder(path: path), listing == nil {
            listing = cached
            container.cache.prefetchSubfolders(of: cached, api: container.api)
        }
        isLoading = true
        defer { isLoading = false }
        do {
            let fresh = try await container.api.folder(path: path)
            container.cache.setFolder(fresh, path: path)
            listing = fresh
            errorMessage = nil
            container.cache.prefetchSubfolders(of: fresh, api: container.api)
        } catch {
            if displayedListing == nil {
                errorMessage = error.localizedDescription
            }
        }
    }
}
