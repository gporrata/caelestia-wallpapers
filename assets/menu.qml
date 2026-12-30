import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Quickshell
import Quickshell.Io
import Quickshell.Wayland

Scope {
    id: root

    property var request: null
    property var pages: []
    property int selected: 0
    property bool finished: false
    property color colourSurface: "#1c1c1c"
    property color colourInk: "#e8e8e8"
    property color colourMuted: "#8a8a8a"
    property color colourHover: "#2e2e2e"
    property color colourLine: "#3a3a3a"

    readonly property var page: pages.length > 0 ? pages[pages.length - 1] : null
    readonly property var pageItems: page && page.items ? page.items : []
    readonly property bool nested: pages.length > 1
    readonly property int rowCount: (nested ? 1 : 0) + pageItems.length
    readonly property string titleText: page && page.title ? page.title : "Wallpapers"

    function rowAt(index) {
        if (nested && index === 0)
            return { id: "back", label: "Back", enabled: true, children: [] };
        const items = pageItems;
        return items[nested ? index - 1 : index];
    }

    function rowLabel(index) {
        const item = rowAt(index);
        if (!item)
            return "";
        const children = item.children || [];
        return children.length > 0 ? item.label + "  ›" : item.label;
    }

    function choose(id) {
        if (finished)
            return;
        finished = true;
        resultFile.setText(id + "\n");
    }

    function goBack() {
        if (pages.length > 1) {
            pages = pages.slice(0, pages.length - 1);
            selected = 0;
            selectEnabled(1);
            return;
        }
        choose("close");
    }

    function activateIndex(index) {
        const item = rowAt(index);
        if (!item || item.enabled === false)
            return;
        const children = item.children || [];
        if (children.length > 0) {
            const next = pages.slice();
            next.push({ title: item.label, items: children });
            pages = next;
            selected = 0;
            selectEnabled(1);
            return;
        }
        if (item.id === "back") {
            goBack();
            return;
        }
        if (item.id)
            choose(item.id);
    }

    function selectEnabled(delta) {
        if (rowCount === 0)
            return;
        let index = selected;
        for (let step = 0; step < rowCount; step++) {
            const item = rowAt(index);
            if (item && item.enabled !== false) {
                selected = index;
                return;
            }
            index = (index + delta + rowCount) % rowCount;
        }
    }

    function moveSelection(delta) {
        if (rowCount === 0)
            return;
        let index = selected;
        for (let step = 0; step < rowCount; step++) {
            index = (index + delta + rowCount) % rowCount;
            const item = rowAt(index);
            if (item && item.enabled !== false) {
                selected = index;
                return;
            }
        }
    }

    function loadRequest(raw) {
        try {
            request = JSON.parse(raw);
            pages = [{ title: request.title || "Wallpapers", items: request.items || [] }];
            selected = 0;
            selectEnabled(1);
        } catch (error) {
            choose("close");
        }
    }

    Component.onCompleted: Quickshell.watchFiles = false

    FileView {
        id: resultFile

        path: String(Quickshell.env("HYPRWPS_MENU_RESULT") || "")
        atomicWrites: true
        blockLoading: true
        printErrors: false
    }

    FileView {
        path: String(Quickshell.env("HYPRWPS_MENU_REQUEST") || "")
        onLoaded: root.loadRequest(text())
        onLoadFailed: root.choose("close")
    }

    Timer {
        interval: Number(Quickshell.env("HYPRWPS_MENU_SMOKE_MS") || 0)
        running: interval > 0 && !root.finished
        onTriggered: root.choose("close")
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
            WlrLayershell.namespace: "hyprwps-menu"
            WlrLayershell.layer: WlrLayer.Overlay
            WlrLayershell.keyboardFocus: WlrKeyboardFocus.Exclusive

            anchors.top: true
            anchors.bottom: true
            anchors.left: true
            anchors.right: true

            Item {
                anchors.fill: parent
                focus: true
                Keys.onEscapePressed: event => {
                    root.goBack();
                    event.accepted = true;
                }
                Keys.onReturnPressed: event => {
                    root.activateIndex(root.selected);
                    event.accepted = true;
                }
                Keys.onEnterPressed: event => {
                    root.activateIndex(root.selected);
                    event.accepted = true;
                }
                Keys.onUpPressed: event => {
                    root.moveSelection(-1);
                    event.accepted = true;
                }
                Keys.onDownPressed: event => {
                    root.moveSelection(1);
                    event.accepted = true;
                }
                Keys.onLeftPressed: event => {
                    if (root.nested)
                        root.goBack();
                    event.accepted = true;
                }
                Component.onCompleted: forceActiveFocus()
                onVisibleChanged: if (visible)
                    forceActiveFocus()

                Rectangle {
                    anchors.fill: parent
                    color: Qt.rgba(0, 0, 0, 0.28)

                    MouseArea {
                        anchors.fill: parent
                        onClicked: root.choose("close")
                    }
                }

                Rectangle {
                    id: card

                    anchors.centerIn: parent
                    width: Math.min(440, parent.width - 48)
                    height: titleItem.implicitHeight + list.implicitHeight + 28
                    radius: 10
                    color: root.colourSurface
                    border.width: 1
                    border.color: root.colourLine
                    clip: true

                    MouseArea {
                        anchors.fill: parent
                    }

                    ColumnLayout {
                        anchors.fill: parent
                        anchors.margins: 10
                        spacing: 8

                        Text {
                            id: titleItem

                            Layout.fillWidth: true
                            Layout.leftMargin: 6
                            Layout.rightMargin: 6
                            text: root.titleText
                            color: root.colourInk
                            font.pixelSize: 16
                            font.weight: Font.Medium
                            elide: Text.ElideRight
                        }

                        ListView {
                            id: list

                            Layout.fillWidth: true
                            implicitHeight: Math.min(contentHeight, Math.max(36, window.height * 0.62))
                            clip: true
                            model: root.rowCount
                            currentIndex: root.selected
                            boundsBehavior: Flickable.StopAtBounds
                            onCurrentIndexChanged: positionViewAtIndex(currentIndex, ListView.Contain)

                            delegate: Rectangle {
                                required property int index

                                width: ListView.view.width
                                height: 34
                                radius: 6
                                color: index === root.selected ? root.colourHover : "transparent"

                                Text {
                                    anchors.fill: parent
                                    anchors.leftMargin: 12
                                    anchors.rightMargin: 12
                                    verticalAlignment: Text.AlignVCenter
                                    text: root.rowLabel(index)
                                    color: {
                                        const item = root.rowAt(index);
                                        return item && item.enabled === false ? root.colourMuted : root.colourInk;
                                    }
                                    font.pixelSize: 14
                                    elide: Text.ElideRight
                                }

                                MouseArea {
                                    anchors.fill: parent
                                    onClicked: root.activateIndex(index)
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
