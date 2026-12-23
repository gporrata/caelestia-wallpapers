import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Quickshell
import Quickshell.Io
import Quickshell.Wayland

Scope {
    id: root

    property var request: null
    property string page: "info"
    property bool finished: false
    property color colourSurface: "#272b2c"
    property color colourInk: "#e0e3e4"
    property color colourAccent: "#85d2e7"
    property color colourOnAccent: "#003640"
    property color colourDanger: "#ffb4ab"
    property color colourLine: "#3f484b"

    function choose(id) {
        if (id === "more") {
            page = "actions";
            return;
        }
        if (finished)
            return;
        finished = true;
        resultFile.setText(id + "\n");
    }

    function dismiss() {
        choose(page === "actions" ? "cancel" : "close");
    }

    function loadRequest(raw) {
        try {
            request = JSON.parse(raw);
        } catch (error) {
            choose("close");
        }
    }

    function applyScheme(raw) {
        try {
            const colours = JSON.parse(raw).colours || {};
            function paint(key, current) {
                const value = colours[key];
                return typeof value === "string" && value.length >= 6 ? "#" + value : current;
            }
            colourSurface = paint("surfaceContainerHigh", colourSurface);
            colourInk = paint("onSurface", colourInk);
            colourAccent = paint("primary", colourAccent);
            colourOnAccent = paint("onPrimary", colourOnAccent);
            colourDanger = paint("error", colourDanger);
            colourLine = paint("outline", colourLine);
        } catch (error) {
        }
    }

    function statePath(name) {
        const state = String(Quickshell.env("XDG_STATE_HOME") || "");
        const home = String(Quickshell.env("HOME") || "");
        const base = state.length > 0 ? state : home + "/.local/state";
        return base + "/caelestia/" + name;
    }

    readonly property string titleText: {
        if (!request)
            return "";
        return page === "actions" ? request.actionsTitle : request.title;
    }
    readonly property string bodyText: {
        if (!request)
            return "";
        return page === "actions" ? request.actionsBody : request.body;
    }
    readonly property var actionButtons: request && page === "actions" && request.buttons ? request.buttons : []

    Component.onCompleted: Quickshell.watchFiles = false

    FileView {
        id: resultFile

        path: String(Quickshell.env("CWPS_DIALOG_RESULT") || "")
        atomicWrites: true
        blockLoading: true
        printErrors: false
    }

    FileView {
        path: String(Quickshell.env("CWPS_DIALOG_REQUEST") || "")
        onLoaded: root.loadRequest(text())
        onLoadFailed: root.choose("close")
    }

    FileView {
        path: root.statePath("scheme.json")
        printErrors: false
        onLoaded: root.applyScheme(text())
    }

    Timer {
        interval: root.request && root.request.smokeMs > 0 ? root.request.smokeMs : 0
        running: interval > 0 && !root.finished
        onTriggered: root.choose("close")
    }

    component DialogButton: Rectangle {
        id: button

        required property string label
        required property string choice
        property bool filled: false
        property bool danger: false
        property bool hovered: false

        implicitWidth: buttonLabel.implicitWidth + 36
        implicitHeight: 40
        radius: 20
        border.width: filled ? 0 : 1
        border.color: danger ? root.colourDanger : root.colourLine
        color: {
            if (button.filled)
                return button.hovered ? Qt.lighter(root.colourAccent, 1.12) : root.colourAccent;
            const tint = button.danger ? root.colourDanger : root.colourInk;
            return button.hovered ? Qt.rgba(tint.r, tint.g, tint.b, 0.12) : "transparent";
        }

        Text {
            id: buttonLabel

            anchors.centerIn: parent
            text: button.label
            font.pixelSize: 14
            font.weight: Font.Medium
            color: button.filled ? root.colourOnAccent : button.danger ? root.colourDanger : root.colourAccent
        }

        MouseArea {
            anchors.fill: parent
            hoverEnabled: true
            cursorShape: Qt.PointingHandCursor
            onContainsMouseChanged: button.hovered = containsMouse
            onClicked: root.choose(button.choice)
        }
    }

    Variants {
        model: Quickshell.screens

        PanelWindow {
            id: window

            required property var modelData

            screen: modelData
            color: "transparent"
            visible: root.request !== null
            exclusionMode: ExclusionMode.Ignore
            exclusiveZone: 0
            WlrLayershell.namespace: "cwps-dialog"
            WlrLayershell.layer: WlrLayer.Overlay
            WlrLayershell.keyboardFocus: WlrKeyboardFocus.Exclusive

            anchors.top: true
            anchors.bottom: true
            anchors.left: true
            anchors.right: true

            Item {
                id: surface

                anchors.fill: parent
                focus: true
                Keys.onEscapePressed: event => {
                    root.dismiss();
                    event.accepted = true;
                }
                Keys.onReturnPressed: event => {
                    root.dismiss();
                    event.accepted = true;
                }
                Keys.onEnterPressed: event => {
                    root.dismiss();
                    event.accepted = true;
                }
                Component.onCompleted: forceActiveFocus()
                onVisibleChanged: if (visible)
                    forceActiveFocus()

                Rectangle {
                    anchors.fill: parent
                    color: Qt.rgba(0, 0, 0, 0.52)

                    MouseArea {
                        anchors.fill: parent
                        onClicked: root.dismiss()
                    }
                }

                Rectangle {
                    id: card

                    readonly property real bodyLimit: Math.min(bodyMeasure.implicitHeight, Math.max(96, window.height * 0.45))

                    anchors.centerIn: parent
                    width: Math.min(640, parent.width - 64)
                    height: Math.min(titleItem.implicitHeight + bodyLimit + buttonRow.implicitHeight + 80, parent.height - 64)
                    radius: 28
                    clip: true
                    color: root.colourSurface
                    border.width: 1
                    border.color: root.colourLine

                    MouseArea {
                        anchors.fill: parent
                    }

                    Text {
                        id: bodyMeasure

                        width: card.width - 48
                        visible: false
                        text: root.bodyText
                        wrapMode: Text.Wrap
                        font.pixelSize: 15
                    }

                    ColumnLayout {
                        id: column

                        anchors.fill: parent
                        anchors.margins: 24
                        spacing: 16

                        Text {
                            id: titleItem

                            Layout.fillWidth: true
                            text: root.titleText
                            color: root.colourInk
                            font.pixelSize: 22
                            font.weight: Font.Medium
                            wrapMode: Text.Wrap
                        }

                        ScrollView {
                            Layout.fillWidth: true
                            Layout.fillHeight: true
                            Layout.preferredHeight: card.bodyLimit
                            ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
                            clip: true

                            TextArea {
                                id: bodyArea

                                width: bodyMeasure.width
                                implicitHeight: bodyMeasure.implicitHeight
                                text: root.bodyText
                                readOnly: true
                                wrapMode: TextEdit.Wrap
                                textFormat: TextEdit.PlainText
                                selectByMouse: true
                                color: root.colourInk
                                selectionColor: root.colourAccent
                                selectedTextColor: root.colourOnAccent
                                font.pixelSize: 15
                                padding: 0
                                background: Rectangle {
                                    color: "transparent"
                                }
                            }
                        }

                        RowLayout {
                            id: buttonRow

                            Layout.alignment: Qt.AlignRight
                            spacing: 8

                            Repeater {
                                model: root.actionButtons

                                DialogButton {
                                    required property var modelData

                                    label: modelData.label
                                    choice: modelData.id
                                    danger: modelData.role === "destructive"
                                }
                            }

                            DialogButton {
                                visible: root.request !== null && root.page === "info" && String(root.request.moreLabel || "").length > 0
                                label: root.request ? String(root.request.moreLabel || "") : ""
                                choice: "more"
                            }

                            DialogButton {
                                visible: root.page === "info"
                                label: root.request ? String(root.request.closeLabel || "Close") : "Close"
                                choice: "close"
                                filled: true
                            }

                            DialogButton {
                                visible: root.page === "actions"
                                label: root.request ? String(root.request.cancelLabel || "Cancel") : "Cancel"
                                choice: "cancel"
                                filled: true
                            }
                        }
                    }
                }
            }
        }
    }
}
