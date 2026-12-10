import SwiftUI

struct NoteDetailView: View {
    let noteId: String
    @Binding var toastMessage: String?

    @Environment(AppContainer.self) private var container
    @Environment(BlossomTheme.self) private var theme
    @Environment(\.dismiss) private var dismiss

    @State private var note: Note?
    @State private var errorMessage: String?
    @State private var isEditing = false
    @State private var confirmDelete = false
    @State private var resolvedRoute: BlossomRoute?
    @State private var pushResolvedRoute = false

    private var displayedNote: Note? {
        note ?? container.cache.note(id: noteId)
    }

    var body: some View {
        VStack(spacing: 0) {
            TerminalTopBar(
                title: displayedNote?.title ?? "",
                showBack: true,
                onBack: { dismiss() },
                trailing: {
                    if let note = displayedNote {
                        HStack(spacing: 6) {
                            TerminalIconButton(systemName: "pencil", role: .focus) {
                                isEditing = true
                            }

                            ShareLink(
                                item: "# \(note.title)\n\n\(note.bodyMd)",
                                subject: Text(note.title)
                            ) {
                                Image(systemName: "square.and.arrow.up")
                                    .font(.system(size: 13, weight: .semibold))
                                    .foregroundStyle(theme.ink)
                                    .frame(width: 30, height: 30)
                                    .background(theme.raised)
                                    .overlay(Rectangle().stroke(theme.borderHi, lineWidth: 1))
                            }

                            TerminalIconButton(systemName: "trash", role: .danger) {
                                confirmDelete = true
                            }
                        }
                    }
                }
            )

            Group {
                if let note = displayedNote {
                    ScrollView {
                        VStack(alignment: .leading, spacing: 12) {
                            VStack(alignment: .leading, spacing: 8) {
                                HStack(spacing: 8) {
                                    TerminalBadge(text: "NOTE", role: .note)
                                    Text(note.path)
                                        .font(.system(size: 11.5, design: .monospaced))
                                        .foregroundStyle(theme.inkDim)
                                        .lineLimit(1)
                                }

                                let meta = [
                                    BlossomFormatters.relativeTime(fromMs: note.updatedAt),
                                    note.source.map { L10n.format("note.source", $0) },
                                    "v\(note.version)",
                                ].compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: "  ·  ")
                                if !meta.isEmpty {
                                    Text(meta)
                                        .font(.system(size: 10.5, design: .monospaced))
                                        .foregroundStyle(theme.inkMuted)
                                }

                                if !note.tags.isEmpty {
                                    FlowLayout(spacing: 6) {
                                        ForEach(note.tags, id: \.self) { tag in
                                            NavigationLink(value: BlossomRoute.search("#\(tag)")) {
                                                TerminalBadge(text: "#\(tag)", role: .meta)
                                            }
                                            .buttonStyle(.plain)
                                        }
                                    }
                                }
                            }
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .terminalCard(background: theme.panel, border: theme.border, padding: 12)

                            if note.bodyMd.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                                Text(L10n.string("note.empty_body"))
                                    .font(.system(size: 13, design: .monospaced))
                                    .foregroundStyle(theme.inkMuted)
                                    .terminalCard()
                                    .frame(maxWidth: .infinity, alignment: .leading)
                            } else {
                                MarkdownView(source: note.bodyMd) { target in
                                    openWikiLink(target: target)
                                }
                                .padding(.top, 4)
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
        .navigationDestination(isPresented: $pushResolvedRoute) {
            if let resolvedRoute {
                switch resolvedRoute {
                case .note(let id):
                    NoteDetailView(noteId: id, toastMessage: $toastMessage)
                case .search(let query):
                    SearchView(initialQuery: query, showBack: true, toastMessage: $toastMessage)
                default:
                    EmptyView()
                }
            }
        }
        .sheet(isPresented: $isEditing) {
            if let note = displayedNote {
                NavigationStack {
                    NoteEditorView(
                        mode: .edit(note: note),
                        toastMessage: $toastMessage,
                        onSaved: { updated in
                            self.note = updated
                            container.cache.setNote(updated)
                            container.cache.invalidateAllFolders()
                        },
                        onReloadRequested: {
                            Task { await reload() }
                        }
                    )
                }
            }
        }
        .alert(L10n.string("note.delete.title"), isPresented: $confirmDelete) {
            Button(L10n.string("common.cancel"), role: .cancel) {}
            Button(L10n.string("common.delete"), role: .destructive) {
                deleteNote()
            }
        } message: {
            Text(L10n.string("note.delete.message"))
        }
        .task(id: noteId) {
            await reload()
        }
    }

    private func reload() async {
        if let cached = container.cache.note(id: noteId), note == nil {
            note = cached
        }
        do {
            let fresh = try await container.api.note(id: noteId)
            container.cache.setNote(fresh)
            note = fresh
            errorMessage = nil
        } catch {
            if displayedNote == nil {
                errorMessage = error.localizedDescription
            }
        }
    }

    private func deleteNote() {
        guard let note = displayedNote else { return }
        Task {
            do {
                try await container.api.deleteNote(id: note.id, version: note.version)
                container.cache.removeNote(id: note.id)
                container.cache.invalidateAllFolders()
                toastMessage = L10n.string("note.toast.deleted")
                dismiss()
            } catch {
                toastMessage = error.localizedDescription
            }
        }
    }

    private func openWikiLink(target: String) {
        Task {
            let hits = (try? await container.api.search(query: target, scope: "notes")) ?? []
            if let match = hits.first(where: { $0.kind == "note" && $0.title.caseInsensitiveCompare(target) == .orderedSame }) {
                resolvedRoute = .note(match.id)
            } else {
                resolvedRoute = .search(target)
            }
            pushResolvedRoute = true
        }
    }
}
