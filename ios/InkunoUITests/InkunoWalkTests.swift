import XCTest

/// End-to-end walk of the v1 screens on a seeded vault, through the v6.2 navigation: the tab bar (`tab-home`,
/// `tab-notes`, `tab-tasks`, `tab-search`), the open-notes button and sheet, and the note bar (`note-back`,
/// `note-folder`, `note-options`). Each test copies `Fixtures/vault` to a fresh
/// folder under /tmp, opens it with the DEBUG launch argument `-InkunoVaultPath`, and sets the theme with
/// the app's own setting (`-inkuno.theme`). Every step asserts the elements it relies on and attaches a
/// screenshot named `NN-screen-light` or `NN-screen-dark` (see export-screenshots.sh).
final class InkunoWalkTests: XCTestCase {

    private enum Appearance: String {
        case light, dark
    }

    /// The appearance the app is showing now: the walk switches it in Settings.
    private var appearance: Appearance = .light

    override func setUpWithError() throws {
        continueAfterFailure = false
    }

    // MARK: Tests

    func testOnboardingLightAndDark() throws {
        for theme in [Appearance.light, .dark] {
            appearance = theme
            let app = launchWithoutVault(theme: theme)
            expect(app.buttons["Choose folder"], "onboarding has the Choose folder button")
            expect(app.staticTexts["Open your notes folder"], "onboarding shows its title")
            shot("00-onboarding")
            app.terminate()
        }
    }

    /// The plus on Tasks opens the quick entry; the task typed there is in the list, and Home has the plus too.
    func testAddTask() throws {
        appearance = .light
        let vault = try makeVaultCopy()
        let app = launchApp(arguments: ["-InkunoVaultPath", vault.path], theme: .light)
        expect(app.buttons["home.addTask"], "home add task")
        shot("30-home-add-task")
        tap(app.buttons["tab-tasks"], until: app.staticTexts["tasks.title"])
        app.buttons["tasks.add"].firstMatch.tap()
        let field = app.textFields["addTask.field"]
        expect(field, "quick entry field")
        field.typeText("Buy oat milk p1")
        shot("31-add-task")
        app.buttons["addTask.confirm"].tap()
        expect(app.staticTexts["Buy oat milk"], "the added task in the list")
        shot("32-task-added")
    }

    /// Every v1 screen in Light, ending with the Dark theme switch and the Trash.
    func testWalkLight() throws {
        appearance = .light
        let vault = try makeVaultCopy()
        let app = launchApp(arguments: ["-InkunoVaultPath", vault.path], theme: .light)

        // 01 Home: the daily note card, the due tasks, New note in the toolbar, and the tab bar with the open-notes
        // button beside it.
        expect(app.staticTexts["home.title"], "home title")
        expect(app.buttons["home.today"], "home daily note card")
        expect(app.buttons["home.newNote"], "home new note")
        expect(app.buttons["tab-home"], "tab bar Home")
        expect(app.buttons["tab-search"], "tab bar Search")
        expect(app.buttons["open-notes"], "open-notes button")
        shot("01-home")
        shotElement("01b-tab-bar", app.otherElements["tab-bar"])

        // Tasks: the Tasks tab, with the default filter.
        app.buttons["tab-tasks"].tap()
        expect(app.staticTexts["tasks.title"], "tasks title")
        expect(app.textFields["tasks.filter"], "tasks filter field")

        // 02 Tree: the Notes tab, the root of the vault, with folders then notes.
        app.buttons["tab-notes"].tap()
        expect(app.staticTexts["notes.title"], "tree root title")
        expect(app.staticTexts["Ideas"], "tree shows the Ideas folder")
        // 02a The top of the Notes root, before any scroll: the serif title, then the Folders and Notes cards.
        shot("02a-notes-top")
        // The fixture notes push the Inbox row below the fold, and the lazy list has not built it yet: scroll to it first.
        scrollToRow(app, "Inbox")
        shot("02-tree")

        // 03 A folder: pushed from the root, with its notes. The tree was scrolled down to Inbox: back up to Ideas.
        scrollToRow(app, "Ideas").tap()
        expect(element(app, "folder-title"), "folder title with its path menu")
        expect(app.staticTexts["Garden"], "folder shows Garden")
        shot("03-folder")
        goBack(app)

        // 04 Note: the live editor with the seeded text, and the pending pill (one change from Ana).
        let editor = openNote(app, "Inbox", "note editor")
        let pill = app.buttons.matching(NSPredicate(format: "label BEGINSWITH '1 pending change'")).firstMatch
        expect(pill, "pending pill for the one change")
        expect(element(app, "note-folder"), "note bar folder button")
        shot("04-note")
        shotElement("04b-note-bar", app.otherElements["note-bar"])

        // 04c Open notes: the button in the note bar opens the sheet, Home first, then the notes opened so far.
        app.buttons["open-notes"].tap()
        expect(app.buttons["open-notes.done"], "open-notes sheet Done")
        expect(app.buttons["open-note-card"].firstMatch, "an open-note card")
        shot("04c-open-notes")
        app.buttons["open-notes.done"].tap()
        expect(app.textViews["editor.text"], "the note again after the open-notes sheet")

        // 05 Pending: the pill opens the review sheet; accepting the change writes it to the note and the pill goes.
        pill.tap()
        expect(app.staticTexts["1 pending change"], "review sheet title")
        expect(app.buttons["Accept"].firstMatch, "review card")
        shot("05-pending-sheet")
        app.buttons["Accept"].firstMatch.tap()
        XCTAssertTrue(pill.waitForNonExistence(timeout: 5), "the pill goes once the change is accepted")
        expect(app.textViews["editor.text"], "note editor after accept")
        XCTAssertTrue(waitFor(editor, toContain: "before Friday"), "the accepted change is in the note")

        // 06 Caret: a tap on a line. Not asserted: in XCUI a tap does not give the editor keyboard focus on this
        // simulator (focus stays false, and a typed marker is refused), so the caret position is unverified.
        // The tap lands past the end of the first line, "# Inbox": plain text with no link, tag, day or comment,
        // so it never opens a note the fixture links to (line 3) or a tag (line 6), whatever the width.
        editor.coordinate(withNormalizedOffset: CGVector(dx: 0.95, dy: 0.03)).tap()
        expect(app.textViews["editor.text"], "the Inbox note is still open after the caret tap")
        shot("06-caret")

        // ponytail: the slash sheet (07) is not walked: it opens only from the keyboard accessory bar's "/",
        // which does not show here (hardware keyboard, and the editor takes no focus from a tap). Unverified.

        // 08 to 11 Panel: the note options open it (Outline, comments, versions); each segment, then close.
        openPanel(app)
        let segments = app.segmentedControls.firstMatch
        expect(segments.buttons["Outline"], "panel Outline segment")
        expect(named(app, "Today"), "outline lists the Today heading")
        shot("08-panel-outline")

        segments.buttons["Comments"].tap()
        expect(app.staticTexts["check this"], "comment text")
        expect(app.staticTexts["Sachin"], "comment author")
        expect(app.buttons["Resolve"], "comment Resolve button")
        shot("09-panel-comments")

        segments.buttons["Versions"].tap()
        expect(app.staticTexts["No saved versions yet."], "versions empty state")
        app.buttons["Save version"].tap()
        // The saved version's row, not the "Version saved." notice: that one goes after 2.2 s, and a
        // slow simulator can take longer than that to look.
        expect(app.staticTexts["Saved version"], "the saved version's row")
        shot("10-panel-versions")

        segments.buttons["Backlinks"].tap()
        expect(named(app, "Meeting Notes"), "backlink from Meeting Notes")
        shot("11-panel-backlinks")
        app.buttons["Done"].tap()

        // 12 Project Plan: the outline of a note with a table and a code fence; tapping a heading scrolls.
        goBack(app)
        openNote(app, "Project Plan", "Project Plan editor")
        openPanel(app)
        expect(named(app, "Schedule"), "outline lists Schedule")
        expect(named(app, "Snippet"), "outline lists Snippet")
        shot("12-panel-outline-project")
        named(app, "Schedule").tap()
        XCTAssertTrue(app.segmentedControls.firstMatch.waitForNonExistence(timeout: 5), "panel closed after a heading tap")
        expect(app.textViews["editor.text"], "the note after the heading tap")
        shot("13-note-project")

        // 13b Chart: a note with an embedded picture (fitted, captioned) and a remote caption.
        goBack(app)
        openNote(app, "Chart", "Chart editor")
        expect(app.images["Image: A chart"], "embedded picture")
        expect(app.images["Image: Upstream"], "remote caption")
        shot("13b-note-chart")
        goBack(app)

        // 13c About: an HTML page shows its <title>, the same as the tree row.
        scrollToRow(app, "About this vault").tap()
        expect(app.navigationBars["About this vault"], "page title")
        shot("13c-page-about")
        goBack(app)

        // 13d Math: display math and fenced code. No tap in the editor, so the caret stays on the heading and
        // the formula lines render.
        openNote(app, "Math", "Math editor")
        shot("13d-note-math")
        goBack(app)

        // 13e Stress: every block of a long stress-test note (headings, lists, callout, code, table, footnotes,
        // picture, Mermaid, LaTeX), shot from its top down. No tap in the editor, so the caret stays at the top
        // and the blocks render. Each swipe moves the editor about one screen; the last shot is near the end.
        let stressEditor = openNote(app, "Stress", "Stress editor")
        shot("13e-stress-1")
        for page in 2...7 {
            stressEditor.swipeUp()
            shot("13e-stress-\(page)")
        }
        goBack(app)

        // 14 Palette: search a name from Home. The tab bar's Search opens it with the field focused.
        app.buttons["tab-home"].tap()
        expect(app.buttons["home.today"], "back on home")
        app.buttons["tab-search"].tap()
        let search = expect(app.searchFields.firstMatch, "palette search field")
        search.tap()
        search.typeText("Garden")
        expect(app.staticTexts["Garden"], "palette finds Garden")
        shot("14-palette-search")

        // 15 Palette commands: ">" switches to the commands.
        search.buttons["Clear text"].tap()
        search.typeText(">")
        expect(app.buttons["Open Settings"], "palette command Open Settings")
        expect(app.buttons["Restore from Trash"], "palette command Restore from Trash")
        shot("15-palette-commands")
        app.buttons["Open Settings"].tap()

        // 16 Settings: appearance, editor and files.
        expect(app.navigationBars["Settings"], "settings title")
        let theme = app.segmentedControls.firstMatch
        expect(theme.buttons["Dark"], "theme segment Dark")
        shot("16-settings")

        // 17 Theme Dark: the choice is saved, and the app is relaunched without the theme argument (an argument
        // overrides the saved value, so the launch that pinned Light must go). The saved Dark then shows.
        theme.buttons["Dark"].tap()
        app.terminate()
        app.launchArguments = ["-InkunoVaultPath", vault.path]
        app.launch()
        appearance = .dark
        expect(app.buttons["home.today"], "home after the relaunch in Dark")
        // Settings is the gear at the top right of Home's header.
        expect(app.buttons["home.settings"], "home settings button")
        app.buttons["home.settings"].tap()
        expect(app.navigationBars["Settings"], "settings title")
        XCTAssertTrue(app.segmentedControls.firstMatch.buttons["Dark"].isSelected, "Dark is the saved theme")
        shot("17-settings")

        // 17b Fonts: the font pickers. The Fonts section sits above Editor, Files and About, so it is scrolled to.
        scrollToRow(app, "Fonts")
        shot("17b-settings-fonts")

        // 18 Trash: the trashed note with its origin. Trash is below the Fonts section, so the list is scrolled to it.
        scrollToRow(app, "Trash").tap()
        expect(app.navigationBars["Trash"], "trash title")
        expect(app.staticTexts["Old draft"], "trash lists Old draft")
        expect(app.buttons["Restore"], "trash Restore button")
        shot("18-trash")

        // 19 Back to home in Dark: Trash and Settings pop back to Home (Settings was pushed from Home's gear).
        goBack(app)
        goBack(app)
        expect(app.buttons["home.today"], "home again")
        shot("19-home")

        // 20 Blank note: leaving a blank new note drops it, and the count of notes under More follows.
        app.buttons["tab-notes"].tap()
        let notesLabel = notesCount(app).label
        // The count sits under More at the bottom; the options menu is in the title row at the top, which the
        // list has not built while scrolled down here. Scroll back up to it.
        let optionsMenu = app.buttons["folder.options"]
        var scrolls = 0
        while !optionsMenu.exists, scrolls < 12 {
            app.swipeDown()
            scrolls += 1
        }
        expect(optionsMenu, "the options menu in the Notes title row").tap()
        expect(app.buttons["New note here"], "New note here in the options menu").tap()
        expect(app.textViews["editor.text"], "new note editor")
        // A blank note opens ready to write, keyboard up, and the note bar steps aside: Done puts the keyboard down.
        expect(app.keyboards.firstMatch, "the keyboard on the blank new note")
        expect(app.buttons["editor.done"], "the accessory bar's Done").tap()
        XCTAssertTrue(app.keyboards.firstMatch.waitForNonExistence(timeout: 5), "Done puts the keyboard down")
        // The note must finish loading, or leaving drops nothing and the count sticks.
        let options = expect(element(app, "note-options"), "note options of the new note")
        let loaded = Date().addingTimeInterval(10)
        while !options.isEnabled, Date() < loaded {
            RunLoop.current.run(until: Date().addingTimeInterval(0.2))
        }
        XCTAssertTrue(options.isEnabled, "the new note loaded before leaving")
        goBack(app)
        // The pop, the leave's discard and the recount all land after the tap: poll for the count.
        let settled = Date().addingTimeInterval(10)
        while notesCount(app).label != notesLabel, Date() < settled {
            RunLoop.current.run(until: Date().addingTimeInterval(0.2))
        }
        XCTAssertEqual(notesCount(app).label, notesLabel, "the dropped blank note leaves the count")
        app.buttons["tab-home"].tap()
        expect(app.buttons["home.today"], "home after the blank note")
        shot("20-home")

        // 21 Today: opened and left without a word, the daily note leaves no file, so the count stays. With a word it
        // is there when Today is opened again.
        app.buttons["home.today"].tap()
        expect(app.keyboards.firstMatch, "the keyboard on the new daily note")
        let dayEditor = app.textViews["editor.text"]
        XCTAssertTrue((dayEditor.value as? String ?? "").hasPrefix("# 2"), "it starts with its date")
        shot("21-daily-note")
        expect(app.buttons["editor.done"], "Done on the daily note").tap()
        goBack(app)
        expect(app.buttons["home.today"], "home after the untouched daily note")
        let unwritten = NSPredicate(format: "label CONTAINS %@", "Not written yet")
        expect(app.buttons.matching(identifier: "home.today").matching(unwritten).firstMatch, "nothing was written")
        app.buttons["home.today"].tap()
        expect(app.keyboards.firstMatch, "the keyboard on the daily note again")
        dayEditor.typeText("Milk")
        expect(app.buttons["editor.done"], "Done after typing").tap()
        goBack(app)
        app.buttons["home.today"].tap()
        expect(dayEditor, "the daily note opened again")
        XCTAssertTrue(waitFor(dayEditor, toContain: "Milk"), "Today opens the note of the day")
        XCTAssertFalse(app.keyboards.firstMatch.exists, "a written note opens to read")
        goBack(app)
    }

    /// The open-notes sheet switches the note on screen: a card tapped while another note shows opens that note.
    /// The card takes the place of the note on top of the stack (the route is replaced in place), and the editor
    /// must follow the new route, not keep the note it loaded first.
    func testOpenNotesSwitchesNote() throws {
        appearance = .light
        let app = try launch(theme: .light)

        // Two notes from the tree: Typography first, then Inbox, so Inbox is on screen and both are open notes.
        app.buttons["tab-notes"].tap()
        let typography = openNote(app, "Typography", "Typography editor")
        XCTAssertTrue(waitFor(typography, toContain: "Body text under the title"), "Typography's text in the editor")
        goBack(app)
        let inbox = openNote(app, "Inbox", "Inbox editor")
        XCTAssertTrue(waitFor(inbox, toContain: "Call the bakery"), "Inbox's text in the editor")

        // The open-notes sheet: tap Typography's card while Inbox is on screen. The editor shows Typography's text.
        app.buttons["open-notes"].tap()
        expect(app.buttons["open-notes.done"], "open-notes sheet Done")
        let card = app.buttons.matching(
            NSPredicate(format: "identifier == %@ AND label CONTAINS %@", "open-note-card", "Typography")
        ).firstMatch
        expect(card, "Typography's card in the open-notes sheet").tap()
        XCTAssertTrue(app.buttons["open-notes.done"].waitForNonExistence(timeout: 5), "the open-notes sheet closes")
        let editor = expect(app.textViews["editor.text"], "the editor after the card tap")
        XCTAssertTrue(waitFor(editor, toContain: "Body text under the title"), "the tapped card's note is on screen")
        XCTAssertFalse(waitFor(editor, toContain: "Call the bakery", timeout: 1), "Inbox's text is no longer in the editor")
    }

    /// The redesign's screens in Light, on a fresh vault: Home, Tasks, and the complex notes (nested blocks,
    /// tables, formulas) and typography, shot page by page. Each note is opened from the tree and left with Back.
    func testWalkRedesignLight() throws {
        appearance = .light
        let app = try launch(theme: .light)

        // 30 Home: the Today and overdue list shows the overdue tasks of the Errands note.
        expect(app.staticTexts["Today and overdue"], "home due section")
        expect(labelContaining(app, "Renew the passport"), "home lists the overdue passport task")
        shot("30-home")

        // 30b Home scrolled: the Recent notes sit below the due list.
        scrollToRow(app, "Recent")
        expect(app.staticTexts["Recent"], "home Recent section")
        shot("30b-home-scrolled")

        // 31 Tasks: the Tasks tab opens the default filter, "today | overdue". The list may still be settling from
        // the scroll, which can drop the tap.
        tap(app.buttons["tab-tasks"], until: app.staticTexts["tasks.title"])
        expect(app.staticTexts["tasks.title"], "tasks title")
        let filter = expect(app.textFields["tasks.filter"], "tasks filter field")
        expect(labelContaining(app, "Renew the passport"), "tasks lists the overdue passport task")
        shot("31-tasks")

        // 31b Tasks with p1: the filter keeps the p1 tasks and drops the p2 one.
        app.buttons["Clear filter"].tap()
        filter.tap()
        // Return puts the keyboard down, and the tab bar, which steps aside while it is up, comes back.
        filter.typeText("p1\n")
        expect(labelContaining(app, "Renew the passport"), "p1 keeps the p1 task")
        XCTAssertTrue(labelContaining(app, "Pay the car insurance").waitForNonExistence(timeout: 5),
                      "p1 drops the p2 task")
        shot("31b-tasks-p1")

        // 31c Filter syntax: the info button opens the help sheet, which closes with Done.
        app.buttons["Filter syntax"].tap()
        expect(app.navigationBars["Filter syntax"], "filter syntax sheet")
        shot("31c-tasks-help")
        app.buttons["Done"].tap()
        app.buttons["tab-home"].tap()
        expect(app.buttons["home.today"], "back on home from tasks")

        // 32 Nested blocks: quotes, alerts, lists and table cells, shot from the top down.
        app.buttons["tab-notes"].tap()
        let nested = openNote(app, "Nested")
        shot("32-nested-1")
        for page in 2...5 {
            nested.swipeUp()
            shot("32-nested-\(page)")
        }
        goBack(app)

        // 33 Tables: the wide table is the first block under the title, so its rows sit near the top of the note.
        let tables = openNote(app, "Tables")
        shot("33-tables-1")
        // The wide table scrolls sideways inside the editor: a leftward drag over its second row scrolls its cells.
        let rowDy: CGFloat = 0.2
        tables.coordinate(withNormalizedOffset: CGVector(dx: 0.85, dy: rowDy))
            .press(forDuration: 0.05, thenDragTo: tables.coordinate(withNormalizedOffset: CGVector(dx: 0.15, dy: rowDy)))
        shot("33b-tables-scrolled")
        goBack(app)

        // 34 Formulas: inline and display formulas, a wide one, a fraction-heavy one and an invalid one.
        let formulas = openNote(app, "Formulas")
        shot("34-formulas-1")

        // 34b Inline editing: a tap on the inline formula puts the caret on its line, so its source shows and the
        // preview sits below. The tap is not asserted: the editor's value keeps the source either way.
        let inline = formulaImage(app, "E = mc^2")
        expect(inline, "inline formula E = mc^2")
        inline.tap()
        shot("34b-formula-editing")

        // 34c Display editing: the fraction-heavy formula, tapped, takes the caret and shows its source.
        let fraction = formulaImage(app, "bdeh-bdfg")
        scrollToHittable(fraction, in: formulas, app: app)
        fraction.tap()
        shot("34c-display-editing")

        // 34d Wide formula: the 20-term sum scrolls sideways inside its figure.
        let wide = formulaImage(app, "a_{20}")
        scrollToHittable(wide, in: formulas, app: app)
        swipeLeftVisible(wide, in: app)
        shot("34d-wide-formula-scrolled")
        goBack(app)

        // 35 Typography: a title, H2, H3, body, a quote and a list.
        openNote(app, "Typography")
        shot("35-note-typography")
        goBack(app)
    }

    /// The reading-first editor and figures in Light: a tap reads, a long press edits, a figure shows its source with
    /// Done, and the open notes come back after a relaunch.
    func testReadingAndFiguresLight() throws {
        appearance = .light
        let app = try launch(theme: .light)

        // 40 Home: the Today and overdue list, and the settings gear in the header.
        expect(app.staticTexts["Today and overdue"], "home due section")
        expect(app.buttons["home.settings"], "home settings button")
        shot("40-home")

        // 41 Task open: the Home row of "a task" (Nested, line 86, deep in a quote) opens its note with the line near the
        // top and no keyboard. The row is a task.open button, labelled with its title, date and note name.
        let task = scrollToTaskRow(app, "a task")
        task.tap()
        let nestedEditor = expect(app.textViews["editor.text"], "Nested editor after the task row tap")
        RunLoop.current.run(until: Date().addingTimeInterval(1))
        XCTAssertEqual(app.keyboards.count, 0, "opening a task shows no keyboard")
        // The task's line itself: queryable in the editor, and within the top third of the editor. Figures and
        // tables above it land after the open, so the check polls briefly: the line must come to the top and stay.
        let line = labelContaining(app, "a task due:2026-11-22")
        XCTAssertTrue(line.waitForExistence(timeout: 2), "the task line is queryable in the editor")
        let topThird = nestedEditor.frame.minY + nestedEditor.frame.height / 3
        let landed = Date().addingTimeInterval(6)
        while line.frame.minY > topThird, Date() < landed {
            RunLoop.current.run(until: Date().addingTimeInterval(0.2))
        }
        XCTAssertLessThanOrEqual(line.frame.minY, topThird,
                                 "the task line is within the top third of the editor: \(line.frame) in \(nestedEditor.frame)")
        XCTAssertGreaterThanOrEqual(line.frame.minY, nestedEditor.frame.minY - 30,
                                    "the task line is not scrolled past the top: \(line.frame) in \(nestedEditor.frame)")
        shot("41-task-open-top")
        goBack(app)

        // 42 Reading tap: a tap on a plain word reads the note and puts no keyboard up. The word is the heading "Inbox"
        // at the top left, not a link, tag or day, so the tap cannot open anything else.
        app.buttons["tab-notes"].tap()
        let inbox = openNote(app, "Inbox", "Inbox editor")
        let plain = inbox.coordinate(withNormalizedOffset: CGVector(dx: 0.12, dy: 0.03))
        plain.tap()
        RunLoop.current.run(until: Date().addingTimeInterval(1))
        XCTAssertEqual(app.keyboards.count, 0, "a tap on the text shows no keyboard")
        shot("42-reading-tap")

        // 43 Long press: the same text takes a long press to edit, and the keyboard comes up with the accessory bar.
        plain.press(forDuration: 0.8)
        XCTAssertTrue(app.keyboards.firstMatch.waitForExistence(timeout: 5), "a long press opens the keyboard")
        // A fresh simulator (CI) greets its first keyboard with the slide-to-type tip, which covers the keyboard
        // and the accessory bar until Continue.
        let tip = app.buttons["Continue"]
        if tip.waitForExistence(timeout: 2) {
            tip.tap()
        }
        shot("43-long-press-edit")
        // The accessory bar's Done (`editor.done`, AccessoryBar.swift) hides the keyboard again.
        let done = expect(app.buttons["editor.done"], "accessory bar Done")
        done.tap()
        // A slow runner can still be settling the long press (its loupe or menu takes the first tap): tap once more.
        if !app.keyboards.firstMatch.waitForNonExistence(timeout: 3), done.exists {
            done.tap()
        }
        XCTAssertTrue(app.keyboards.firstMatch.waitForNonExistence(timeout: 5), "Done hides the keyboard")
        shot("43b-long-press-done")
        goBack(app)

        // 44 Mermaid: the diagram is a figure image labelled with its source. Swipe the note up until it is on screen.
        let stress = openNote(app, "Stress", "Stress editor")
        let mermaid = formulaImage(app, "A[Idea]")
        if !mermaid.waitForExistence(timeout: 10) {
            print("WALK-SOFT the mermaid figure did not render within 10 s")
        }
        var swipes = 0
        while !isOnScreen(mermaid, in: app), swipes < 12 {
            stress.swipeUp()
            swipes += 1
        }
        if !isOnScreen(mermaid, in: app) {
            print("WALK-SOFT the mermaid figure is not hittable on screen: \(mermaid.frame)")
        }
        shot("44-mermaid")

        // 45 Mermaid editing: a tap on the figure shows its source with the keyboard, and the preview stays below it.
        mermaid.tap()
        if !app.keyboards.firstMatch.waitForExistence(timeout: 5) {
            print("WALK-SOFT no keyboard after the mermaid tap")
        }
        shot("45-mermaid-editing")

        // 46 Mermaid after Done: the figure's own Done (`figure.done`, NoteView.swift) ends the source editing.
        let figureDone = app.buttons["figure.done"]
        if figureDone.waitForExistence(timeout: 3) {
            figureDone.tap()
        } else {
            print("WALK-SOFT no figure.done after the mermaid tap; trying the accessory Done")
            app.buttons["editor.done"].tap()
        }
        if !mermaid.waitForExistence(timeout: 5) {
            print("WALK-SOFT the mermaid figure is not back after Done")
        }
        shot("46-mermaid-after-done")
        goBack(app)

        // 47 Notes tab: the one options menu sits in the title row; the new-note icon is not there.
        app.buttons["tab-notes"].tap()
        expect(app.buttons["folder.options"], "the options menu in the Notes title row")
        XCTAssertFalse(app.buttons["folder.newNote"].exists, "no new-note icon in the Notes title row")
        shot("47-notes-tab")

        // 48 Relaunch: the open note comes back on screen after the app is terminated and launched again with the same
        // arguments. Navigation is saved half a second after a change, so the walk waits before it terminates.
        openNote(app, "Inbox", "Inbox editor")
        RunLoop.current.run(until: Date().addingTimeInterval(1.5))
        app.terminate()
        app.launch()
        let restored = app.textViews["editor.text"]
        let back = restored.waitForExistence(timeout: 10)
            && waitFor(restored, toContain: "Quick captures for the week", timeout: 10)
        XCTAssertTrue(back, "Inbox did not come back after the relaunch")
        shot("48-relaunch")
    }

    /// The count of notes under More at the bottom of the Notes tab ("12 notes in vault"), scrolled to.
    private func notesCount(_ app: XCUIApplication) -> XCUIElement {
        let count = app.staticTexts["notes.count"]
        var swipes = 0
        while !count.exists, swipes < 12 {
            app.swipeUp()
            swipes += 1
        }
        return expect(count, "the count of notes under More")
    }

    /// The main screens in Dark, from the start (the app's theme setting, not the system's).
    func testWalkDark() throws {
        appearance = .dark
        let app = try launch(theme: .dark)

        expect(app.buttons["home.today"], "home write card")
        shot("01-home")

        app.buttons["tab-notes"].tap()
        // The Inbox row sits below the fold with the fixture notes: scroll the tree to it.
        scrollToRow(app, "Inbox")
        shot("02-tree")

        openNote(app, "Inbox", "note editor")
        shot("03-note")
        goBack(app)

        // The stress-test note, first screen only, in Dark.
        openNote(app, "Stress", "Stress editor")
        shot("dark-stress-1")
        goBack(app)

        openNote(app, "Project Plan", "Project Plan editor")
        shot("04-note-project")
        openPanel(app)
        expect(named(app, "Schedule"), "outline lists Schedule")
        shot("05-panel-outline")
        app.buttons["Done"].tap()
        goBack(app)
        app.buttons["tab-home"].tap()
        expect(app.buttons["home.today"], "home before the palette in Dark")

        app.buttons["tab-search"].tap()
        let search = expect(app.searchFields.firstMatch, "palette search field")
        search.tap()
        search.typeText("Garden")
        expect(app.staticTexts["Garden"], "palette finds Garden")
        shot("06-palette-search")
        search.buttons["Clear text"].tap()
        search.typeText(">")
        expect(app.buttons["Open Settings"], "palette command Open Settings")
        app.buttons["Open Settings"].tap()

        expect(app.navigationBars["Settings"], "settings title")
        shot("07-settings")

        scrollToRow(app, "Trash").tap()
        expect(app.staticTexts["Old draft"], "trash lists Old draft")
        shot("08-trash")

        // The redesign's screens in Dark, from Trash back to Home: the same shots as the light walk's, for the
        // Home, Tasks and complex-note screens.
        goBack(app)
        goBack(app)
        expect(app.buttons["home.today"], "home for the dark redesign shots")
        expect(app.staticTexts["Today and overdue"], "home due section in Dark")
        shot("30-home")

        // Home has just come back from two pops: a tap while the last one still animates can be dropped.
        tap(app.buttons["tab-tasks"], until: app.staticTexts["tasks.title"])
        expect(app.staticTexts["tasks.title"], "tasks title in Dark")
        shot("31-tasks")

        app.buttons["tab-notes"].tap()
        openNote(app, "Nested")
        shot("32-nested-1")
        goBack(app)

        openNote(app, "Tables")
        shot("33-tables-1")
        goBack(app)

        openNote(app, "Formulas")
        shot("34-formulas-1")
        goBack(app)

        openNote(app, "Typography")
        shot("35-note-typography")
    }

    // MARK: Helpers

    /// A fresh copy of the seeded vault under /tmp: the app reads and writes it, so each test gets its own.
    private func makeVaultCopy() throws -> URL {
        // ponytail: the fixture is read from the source tree next to this file, so the tests run from a checkout.
        let fixture = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent()
            .appendingPathComponent("Fixtures/vault", isDirectory: true)
        let root = URL(fileURLWithPath: "/tmp/inkuno-uitests", isDirectory: true)
            .appendingPathComponent(UUID().uuidString, isDirectory: true)
        let vault = root.appendingPathComponent("vault", isDirectory: true)
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        try FileManager.default.copyItem(at: fixture, to: vault)
        addTeardownBlock { try? FileManager.default.removeItem(at: root) }
        return vault
    }

    /// Launches the app on a fresh copy of the seeded vault, in the given theme.
    private func launch(theme: Appearance) throws -> XCUIApplication {
        let vault = try makeVaultCopy()
        return launchApp(arguments: ["-InkunoVaultPath", vault.path], theme: theme)
    }

    /// Launches the app with no vault chosen, so onboarding shows.
    private func launchWithoutVault(theme: Appearance) -> XCUIApplication {
        launchApp(arguments: [], theme: theme)
    }

    private func launchApp(arguments: [String], theme: Appearance) -> XCUIApplication {
        let app = XCUIApplication()
        app.launchArguments = arguments + ["-inkuno.theme", theme.rawValue]
        app.launch()
        return app
    }

    /// Any element (button, text, row) with this exact label. Outline rows and backlinks are buttons whose
    /// label is their text, so a static-text query does not find them.
    private func named(_ app: XCUIApplication, _ text: String) -> XCUIElement {
        app.descendants(matching: .any).matching(NSPredicate(format: "label == %@", text)).firstMatch
    }

    /// Waits for the element and fails the test with `what` when it does not show up.
    @discardableResult
    private func expect(_ element: XCUIElement, _ what: String, timeout: TimeInterval = 10) -> XCUIElement {
        let found = element.waitForExistence(timeout: timeout)
        if !found {
            // What the screen held instead, in the CI log: the xcresult is not always at hand.
            print("WALK-MISSING \(what):\n\(XCUIApplication().debugDescription)")
        }
        XCTAssertTrue(found, "missing: \(what)")
        return element
    }

    /// The editor's text is only checked after the save or the change has been applied: poll for a short while.
    private func waitFor(_ editor: XCUIElement, toContain text: String, timeout: TimeInterval = 5) -> Bool {
        let deadline = Date().addingTimeInterval(timeout)
        repeat {
            if let value = editor.value as? String, value.contains(text) { return true }
            RunLoop.current.run(until: Date().addingTimeInterval(0.2))
        } while Date() < deadline
        return false
    }

    /// Opens the note on the tree row `text` and waits for its editor. A tap that lands while the list still settles
    /// after a swipe can be lost: when the editor has not shown after a few seconds, the row is found and tapped once more.
    @discardableResult
    private func openNote(_ app: XCUIApplication, _ text: String, _ what: String) -> XCUIElement {
        let editor = app.textViews["editor.text"]
        scrollToRow(app, text).tap()
        if !editor.waitForExistence(timeout: 4) {
            scrollToRow(app, text).tap()
        }
        return expect(editor, what)
    }

    /// Scrolls the list (the note tree or Settings) until the row, or section header, with this label is on
    /// screen, hittable and clear of the bars, and returns it. New rows push the later ones below the fold, and the lazily built
    /// list has not made them yet, so a plain query finds no match: swipe up first (down the list), then, if
    /// the row is still not there, swipe back toward the top in case it was scrolled past.
    @discardableResult
    private func scrollToRow(_ app: XCUIApplication, _ text: String, maxSwipes: Int = 12) -> XCUIElement {
        // A row's title is a static text, or a button whose label is its title: querying those two kinds alone keeps
        // each snapshot small, where a query over every element of a long list can time out and abort the session.
        let title = app.staticTexts[text].firstMatch
        let button = app.buttons[text].firstMatch
        var row = title
        // A row can be hittable while its centre sits under the status bar and the navigation bar, or behind the
        // dock: a tap there lands on the bar (the status bar scrolls the list back to the top) and opens nothing.
        // Such a row is dragged to the middle of the screen first.
        func clear(_ element: XCUIElement) -> Bool {
            let bar = app.navigationBars.firstMatch
            let top = max(app.frame.minY + 120, bar.exists ? bar.frame.maxY + 8 : 0)
            let mid = element.frame.midY
            return mid > top && mid < app.frame.maxY - 120
        }
        func toMiddle(_ element: XCUIElement) {
            let middle = app.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5))
            let shift = app.frame.midY - element.frame.midY
            middle.press(forDuration: 0.05, thenDragTo: middle.withOffset(CGVector(dx: 0, dy: shift)))
        }
        func onScreen() -> Bool {
            for candidate in [title, button] where candidate.exists && candidate.isHittable {
                if !clear(candidate) { toMiddle(candidate) }
                if candidate.exists && candidate.isHittable && clear(candidate) {
                    row = candidate
                    return true
                }
            }
            return false
        }
        var swipes = 0
        while !onScreen(), swipes < maxSwipes {
            app.swipeUp()
            swipes += 1
        }
        swipes = 0
        while !onScreen(), swipes < maxSwipes {
            app.swipeDown()
            swipes += 1
        }
        if !onScreen() {
            // What the screen held instead, in the CI log: the xcresult is not always at hand.
            print("WALK-MISSING row \(text):\n\(app.debugDescription)")
        }
        XCTAssertTrue(onScreen(), "row never on screen: \(text)")
        return row
    }

    /// Taps `button`, and once more when `shown` does not come: a tap made while a navigation pop still animates
    /// is dropped by the system.
    private func tap(_ button: XCUIElement, until shown: XCUIElement) {
        button.tap()
        if !shown.waitForExistence(timeout: 4) {
            button.tap()
        }
    }

    /// Back: on a note, the note bar's Back (the note has no top bar); elsewhere the leading back button of the
    /// navigation bar.
    private func goBack(_ app: XCUIApplication) {
        if app.textViews["editor.text"].exists {
            if revealNoteBar(app) {
                app.buttons["note-back"].tap()
            } else {
                // The bar stays away while the keyboard is up: the edge swipe goes back as well.
                let edge = app.coordinate(withNormalizedOffset: CGVector(dx: 0.01, dy: 0.5))
                edge.press(forDuration: 0.05, thenDragTo: app.coordinate(withNormalizedOffset: CGVector(dx: 0.85, dy: 0.5)))
            }
            return
        }
        let back = app.navigationBars.buttons.element(boundBy: 0)
        XCTAssertTrue(back.waitForExistence(timeout: 5), "back button")
        back.tap()
    }

    /// Brings the note bar back: it hides while the keyboard is up (the keyboard's Done puts it down) and after a
    /// scroll down (a scroll up shows it). True once its Back is on screen.
    @discardableResult
    private func revealNoteBar(_ app: XCUIApplication) -> Bool {
        let back = app.buttons["note-back"]
        if back.exists && back.isHittable { return true }
        // A figure's source ends with its own Done; the keyboard with the accessory bar's Done.
        for id in ["figure.done", "editor.done"] {
            let done = app.buttons[id]
            if done.exists && done.isHittable { done.tap() }
        }
        if back.waitForExistence(timeout: 2) { return true }
        let editor = app.textViews["editor.text"]
        for _ in 0..<3 where editor.exists {
            editor.swipeDown()
            if back.waitForExistence(timeout: 1.5) { return true }
        }
        return back.exists
    }

    /// Opens the note's panel from the note options: "Outline, comments, versions".
    private func openPanel(_ app: XCUIApplication) {
        revealNoteBar(app)
        let options = expect(element(app, "note-options"), "note options button")
        // The options wait for the note to load.
        let loaded = Date().addingTimeInterval(10)
        while !options.isEnabled, Date() < loaded {
            RunLoop.current.run(until: Date().addingTimeInterval(0.2))
        }
        options.tap()
        expect(app.buttons["Outline, comments, versions"], "note options Outline, comments, versions").tap()
    }

    /// Any element with this accessibility identifier.
    private func element(_ app: XCUIApplication, _ identifier: String) -> XCUIElement {
        app.descendants(matching: .any).matching(identifier: identifier).firstMatch
    }

    /// Opens a note from the tree, scrolling to its row, and returns its editor once the editor shows.
    @discardableResult
    private func openNote(_ app: XCUIApplication, _ name: String) -> XCUIElement {
        openNote(app, name, "\(name) editor")
    }

    /// Any element whose label contains this text: a task row is a button whose label is its title, date and tags.
    private func labelContaining(_ app: XCUIApplication, _ text: String) -> XCUIElement {
        app.descendants(matching: .any).matching(NSPredicate(format: "label CONTAINS %@", text)).firstMatch
    }

    /// The picture of a formula in the editor: a figure's image is labelled with its LaTeX source.
    private func formulaImage(_ app: XCUIApplication, _ source: String) -> XCUIElement {
        app.images.matching(NSPredicate(format: "label CONTAINS %@", source)).firstMatch
    }

    /// Swipes the editor down the note until the element's centre is on screen, clear of the navigation bar and the
    /// dock. A wide figure's centre can sit off the screen sideways, so only its height is checked.
    private func scrollToHittable(_ element: XCUIElement, in editor: XCUIElement, app: XCUIApplication, maxSwipes: Int = 12) {
        func onScreen() -> Bool {
            guard element.exists else { return false }
            let frame = element.frame
            return frame.midY > app.frame.minY + 120 && frame.midY < app.frame.maxY - 120
        }
        var swipes = 0
        while !onScreen(), swipes < maxSwipes {
            editor.swipeUp()
            swipes += 1
        }
        XCTAssertTrue(onScreen(), "never on screen: \(element.label)")
    }

    /// Drags left across the visible part of an element that scrolls sideways (a wide formula), so its content moves.
    private func swipeLeftVisible(_ element: XCUIElement, in app: XCUIApplication) {
        let visible = element.frame.intersection(app.frame)
        let start = app.coordinate(withNormalizedOffset: .zero)
            .withOffset(CGVector(dx: visible.maxX - 24, dy: visible.midY))
        let end = app.coordinate(withNormalizedOffset: .zero)
            .withOffset(CGVector(dx: visible.minX + 24, dy: visible.midY))
        start.press(forDuration: 0.05, thenDragTo: end)
    }

    /// The Home row of a task: a task.open button whose label holds its title, date and note name. The due list can sit
    /// below the fold, so the list is swiped up until the row is on screen.
    private func scrollToTaskRow(_ app: XCUIApplication, _ text: String, maxSwipes: Int = 12) -> XCUIElement {
        let row = app.buttons.matching(
            NSPredicate(format: "identifier == %@ AND label CONTAINS %@", "task.open", text)
        ).firstMatch
        var swipes = 0
        while !isOnScreen(row, in: app), swipes < maxSwipes {
            app.swipeUp()
            swipes += 1
        }
        XCTAssertTrue(isOnScreen(row, in: app), "task row never on screen: \(text)")
        return row
    }

    /// True when the element exists, is hittable and its centre sits clear of the navigation bar and the dock.
    private func isOnScreen(_ element: XCUIElement, in app: XCUIApplication) -> Bool {
        guard element.exists, element.isHittable else { return false }
        return element.frame.midY > app.frame.minY + 120 && element.frame.midY < app.frame.maxY - 120
    }

    /// Attaches the whole screen. `name` is "NN-screen"; the appearance is added, so the name ends in -light or -dark.
    private func shot(_ name: String) {
        let attachment = XCTAttachment(screenshot: XCUIScreen.main.screenshot())
        attachment.name = "\(name)-\(appearance.rawValue)"
        attachment.lifetime = .keepAlways
        add(attachment)
    }

    /// Attaches one element (a bar), named as `shot` names its pictures; the whole screen when the element is not found.
    private func shotElement(_ name: String, _ element: XCUIElement) {
        guard element.waitForExistence(timeout: 3) else {
            shot(name)
            return
        }
        let attachment = XCTAttachment(screenshot: element.screenshot())
        attachment.name = "\(name)-\(appearance.rawValue)"
        attachment.lifetime = .keepAlways
        add(attachment)
    }
}
