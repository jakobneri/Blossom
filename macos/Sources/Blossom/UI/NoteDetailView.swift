import AppKit
import SwiftUI

struct NoteDetailView: View {
    let noteId: String
    @Binding var toastMessage: String?

    @Environment(AppContainer.self) private var container
    @Environment(AppNavigation.self) private var nav
    @Environment(BlossomTheme.self) private var theme
    @Environment(\.dismiss) private var dismiss

    @State private var note: Note?
    @State private var errorMessage: String?
    @State private var isEditing = false
    @State private var confirmDelete = false

    var body: some View {
        Group {
            if let note {
                ScrollView {
                    VStack(alignment: .leading, spacing: 10) {
                        Text(note.path)
                            .font(.caption)
                            .foregroundStyle(theme.muted)
                            .textSelection(.enabled)

                        let meta = [
                            BlossomFormatters.relativeTime(fromMs: note.updatedAt),
                            note.source.map { L10n.format("note.source", $0) },
                        ].compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: "  ·  ")
                        if !meta.isEmpty {
                            Text(meta)
                                .font(.caption2)
                                .foregroundStyle(theme.muted)
                        }

                        if !note.tags.isEmpty {
                            FlowLayout(spacing: 6) {
                                ForEach(note.tags, id: \.self) { tag in
                                    NavigationLink(value: BlossomRoute.search("#\(tag)")) {
                                        Text("#\(tag)")
                                            .font(.caption.weight(.medium))
                                            .foregroundStyle(theme.blush)
                                            .padding(.horizontal, 10)
                                            .padding(.vertical, 5)
                                            .background(theme.slate, in: Capsule())
                                            .overlay(Capsule().stroke(theme.line, lineWidth: 1))
                                    }
                                    .buttonStyle(.plain)
                                }
                            }
                            .padding(.top, 2)
                        }

                        Divider().overlay(theme.line).padding(.vertical, 4)

                        if note.bodyMd.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                            Text(L10n.string("note.empty_body"))
                                .font(.body)
                                .foregroundStyle(theme.muted)
                        } else {
                            MarkdownView(source: note.bodyMd) { target in
                                openWikiLink(target: target)
                            }
                            .textSelection(.enabled)
                        }
                    }
                    .padding(.horizontal, 28)
                    .padding(.vertical, 20)
                    .blossomReadableWidth()
                }
                .background(theme.backgroundGradient.ignoresSafeArea())
            } else if let errorMessage {
                ErrorRetryView(message: errorMessage) {
                    Task { await reload() }
                }
                .background(theme.backgroundGradient.ignoresSafeArea())
            } else {
                ProgressView(L10n.string("common.loading"))
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                    .background(theme.backgroundGradient.ignoresSafeArea())
            }
        }
        .navigationTitle(note?.title ?? "")
        .toolbar {
            if let note {
                ToolbarItemGroup(placement: .primaryAction) {
                    Button {
                        isEditing = true
                    } label: {
                        Image(systemName: "pencil")
                    }
                    .keyboardShortcut("e")
                    .help(L10n.string("common.edit"))

                    Menu {
                        ShareLink(
                            item: "# \(note.title)\n\n\(note.bodyMd)",
                            subject: Text(note.title)
                        ) {
                            Label(L10n.string("common.share"), systemImage: "square.and.arrow.up")
                        }

                        Button {
                            NSPasteboard.general.clearContents()
                            NSPasteboard.general.setString(note.bodyMd, forType: .string)
                            toastMessage = L10n.string("note.toast.copied")
                        } label: {
                            Label(L10n.string("note.copy_markdown"), systemImage: "doc.on.doc")
                        }

                        Divider()

                        Button(role: .destructive) {
                            confirmDelete = true
                        } label: {
                            Label(L10n.string("common.delete"), systemImage: "trash")
                        }
                    } label: {
                        Image(systemName: "ellipsis.circle")
                    }
                }
            }
        }
        .sheet(isPresented: $isEditing) {
            if let note {
                NavigationStack {
                    NoteEditorView(
                        mode: .edit(note: note),
                        toastMessage: $toastMessage,
                        onSaved: { updated in
                            self.note = updated
                            nav.reload()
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
        .task(id: "\(noteId)|\(nav.reloadTick)") {
            await reload()
        }
    }

    private func reload() async {
        do {
            note = try await container.api.note(id: noteId)
            errorMessage = nil
        } catch {
            errorMessage = error.localizedDescription
        }
    }

    private func deleteNote() {
        guard let note else { return }
        Task {
            do {
                try await container.api.deleteNote(id: note.id, version: note.version)
                toastMessage = L10n.string("note.toast.deleted")
                dismiss()
                nav.reload()
            } catch {
                toastMessage = error.localizedDescription
            }
        }
    }

    private func openWikiLink(target: String) {
        Task {
            let hits = (try? await container.api.search(query: target, scope: "notes")) ?? []
            if let match = hits.first(where: { $0.kind == "note" && $0.title.caseInsensitiveCompare(target) == .orderedSame }) {
                nav.push(.note(match.id))
            } else {
                nav.push(.search(target))
            }
        }
    }
}
