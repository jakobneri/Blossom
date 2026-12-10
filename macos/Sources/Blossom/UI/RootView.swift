import Observation
import SwiftUI

/// The five areas of the iOS tab bar, shown as a sidebar on the Mac.
enum SidebarSection: String, CaseIterable, Identifiable, Hashable {
    case notes, search, graph, knowledge, more

    var id: String { rawValue }

    var title: String { L10n.string("tab.\(rawValue)") }

    var icon: String {
        switch self {
        case .notes: return "folder.fill"
        case .search: return "magnifyingglass"
        case .graph: return "point.3.connected.trianglepath.dotted"
        case .knowledge: return "lightbulb.fill"
        case .more: return "gearshape.fill"
        }
    }
}

/// Window-wide navigation state, shared with the menu bar commands.
@Observable
@MainActor
final class AppNavigation {
    var section: SidebarSection? = .notes
    var paths: [SidebarSection: NavigationPath] = [:]
    var toastMessage: String?
    var showQuickCapture = false
    var newNoteFolder: String?
    /// Folder shown by the most recently visible folder list; new notes default to it.
    var currentFolder = ""
    /// Bumped by ⌘R and after edits; list screens reload when it changes.
    private(set) var reloadTick = 0

    var activeSection: SidebarSection { section ?? .notes }

    func select(_ section: SidebarSection) {
        if self.section == section {
            paths[section] = NavigationPath()
        }
        self.section = section
    }

    func push(_ route: BlossomRoute) {
        paths[activeSection, default: NavigationPath()].append(route)
    }

    func goBack() {
        guard var path = paths[activeSection], !path.isEmpty else { return }
        path.removeLast()
        paths[activeSection] = path
    }

    func requestNewNote(folder: String? = nil) {
        newNoteFolder = folder ?? (activeSection == .notes ? currentFolder : "")
    }

    func reload() {
        reloadTick += 1
    }

    func reset() {
        section = .notes
        paths = [:]
        currentFolder = ""
        newNoteFolder = nil
        showQuickCapture = false
    }

    func pathBinding(for section: SidebarSection) -> Binding<NavigationPath> {
        Binding(
            get: { self.paths[section] ?? NavigationPath() },
            set: { self.paths[section] = $0 }
        )
    }
}

struct RootView: View {
    @Environment(AuthManager.self) private var auth
    @Environment(BlossomTheme.self) private var theme

    var body: some View {
        Group {
            if auth.session == nil {
                LoginView()
            } else {
                MainSplitView()
            }
        }
        .background(theme.backgroundGradient.ignoresSafeArea())
    }
}

struct MainSplitView: View {
    @Environment(AppNavigation.self) private var nav
    @Environment(OutboxStore.self) private var outbox
    @Environment(BlossomTheme.self) private var theme

    var body: some View {
        @Bindable var nav = nav

        NavigationSplitView {
            // Own selection styling: the system highlight follows the macOS accent colour (blue),
            // the iOS tab bar uses the Blossom rose.
            List {
                ForEach(SidebarSection.allCases) { section in
                    SidebarRow(section: section, isSelected: nav.activeSection == section) {
                        nav.select(section)
                    }
                    .badge(section == .more ? outbox.items.count : 0)
                    .listRowInsets(EdgeInsets(top: 1, leading: 8, bottom: 1, trailing: 8))
                }
            }
            .listStyle(.sidebar)
            .navigationSplitViewColumnWidth(min: 170, ideal: 200, max: 260)
            .safeAreaInset(edge: .bottom) {
                Button {
                    nav.showQuickCapture = true
                } label: {
                    Label(L10n.string("capture.title"), systemImage: "plus.circle.fill")
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .foregroundStyle(theme.rose)
                .padding(.horizontal, 16)
                .padding(.vertical, 12)
                .help(L10n.string("settings.capture.subtitle"))
            }
        } detail: {
            NavigationStack(path: nav.pathBinding(for: nav.activeSection)) {
                sectionRoot(nav.activeSection)
                    .navigationDestination(for: BlossomRoute.self) { route in
                        destination(for: route)
                    }
            }
            .id(nav.activeSection)
        }
        .tint(theme.rose)
        .blossomToast($nav.toastMessage)
        .sheet(item: Binding(
            get: { nav.newNoteFolder.map(NewNoteRequest.init) },
            set: { if $0 == nil { nav.newNoteFolder = nil } }
        )) { request in
            NavigationStack {
                NoteEditorView(
                    mode: .new(defaultFolder: request.folder),
                    toastMessage: $nav.toastMessage,
                    onSaved: { note in
                        nav.reload()
                        nav.push(.note(note.id))
                    }
                )
            }
        }
        .sheet(isPresented: $nav.showQuickCapture) {
            QuickCaptureSheet(toastMessage: $nav.toastMessage)
        }
    }

    @ViewBuilder
    private func sectionRoot(_ section: SidebarSection) -> some View {
        @Bindable var nav = nav
        switch section {
        case .notes:
            FolderView(path: "", toastMessage: $nav.toastMessage)
        case .search:
            SearchView(initialQuery: "", toastMessage: $nav.toastMessage)
        case .graph:
            BlossomWebViewScreen(
                title: L10n.string("tab.graph"),
                page: "graph",
                onOpenNote: { id in nav.push(.note(id)) },
                onOpenEntity: { id in nav.push(.entity(id)) }
            )
        case .knowledge:
            KnowledgeView(toastMessage: $nav.toastMessage)
        case .more:
            SettingsView(toastMessage: $nav.toastMessage)
        }
    }

    @ViewBuilder
    private func destination(for route: BlossomRoute) -> some View {
        @Bindable var nav = nav
        switch route {
        case .folder(let path):
            FolderView(path: path, toastMessage: $nav.toastMessage)
        case .note(let id):
            NoteDetailView(noteId: id, toastMessage: $nav.toastMessage)
        case .search(let query):
            SearchView(initialQuery: query, toastMessage: $nav.toastMessage)
        case .stats:
            webScreen(title: L10n.string("settings.stats"), page: "stats")
        case .appearance:
            webScreen(title: L10n.string("settings.appearance"), page: "settings")
        case .codeList:
            CodeListView()
        case .code(let id, let symbol):
            let encoded = symbol?.addingPercentEncoding(withAllowedCharacters: .urlQueryAllowed)
            webScreen(
                title: L10n.string("code.title"),
                page: encoded.map { "code/\(id)?symbol=\($0)" } ?? "code/\(id)"
            )
        case .entity(let id):
            webScreen(title: L10n.string("entity.title"), page: "e/\(id)")
        }
    }

    private func webScreen(title: String, page: String) -> some View {
        BlossomWebViewScreen(
            title: title,
            page: page,
            onOpenNote: { id in nav.push(.note(id)) },
            onOpenEntity: { id in nav.push(.entity(id)) }
        )
    }
}

private struct SidebarRow: View {
    let section: SidebarSection
    let isSelected: Bool
    let action: () -> Void

    @Environment(BlossomTheme.self) private var theme
    @State private var hovering = false

    var body: some View {
        Button(action: action) {
            Label {
                Text(section.title)
                    .fontWeight(isSelected ? .semibold : .regular)
                    .foregroundStyle(isSelected ? theme.blush : theme.ink)
            } icon: {
                Image(systemName: section.icon)
                    .foregroundStyle(theme.rose)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.vertical, 5)
            .padding(.horizontal, 8)
            .background(
                RoundedRectangle(cornerRadius: 6, style: .continuous)
                    .fill(isSelected ? theme.rose.opacity(0.22) : (hovering ? theme.slateHigh.opacity(0.5) : .clear))
            )
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { hovering = $0 }
    }
}

private struct NewNoteRequest: Identifiable {
    let folder: String
    var id: String { folder }
}
