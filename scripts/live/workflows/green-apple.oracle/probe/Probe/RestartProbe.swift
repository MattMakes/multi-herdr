import XCTest

@MainActor
final class RestartProbe: XCTestCase {
    private static let timerName = "Oat porridge"

    func testTimerStaysAfterRestart() {
        continueAfterFailure = false
        let app = XCUIApplication(bundleIdentifier: "com.example.tinytimer")
        app.launch()
        press(app.buttons["Add timer"].firstMatch)
        let field = app.textFields["Name"].firstMatch
        press(field)
        field.typeText(Self.timerName)
        press(app.buttons["Save"].firstMatch)
        XCTAssertTrue(timer(in: app).waitForExistence(timeout: 20), "the list does not show the new timer")
        app.terminate()
        app.launch()
        XCTAssertTrue(timer(in: app).waitForExistence(timeout: 20), "the timer is gone after a restart")
    }

    private func timer(in app: XCUIApplication) -> XCUIElement {
        let named = NSPredicate(format: "label CONTAINS %@", Self.timerName)
        return app.descendants(matching: .any).matching(named).firstMatch
    }

    private func press(_ element: XCUIElement) {
        XCTAssertTrue(element.waitForExistence(timeout: 20), "the app has no \(element)")
        element.tap()
    }
}
