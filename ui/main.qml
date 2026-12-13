import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

ApplicationWindow {
    id: win
    width: 840
    height: 560
    visible: true
    title: "OMG Theme Switcher"

    property var moods: []
    property string message: ""
    property string raw: ""

    function load() {
        const x = new XMLHttpRequest()
        x.open("GET", Qt.resolvedUrl("moods.json"), false)
        x.send()
        if (x.responseText && x.responseText !== raw) {
            raw = x.responseText
            const doc = JSON.parse(raw)
            moods = doc.moods
            message = doc.message
        }
    }

    function send(cmd) {
        console.info("omg:" + cmd)
    }

    Component.onCompleted: load()

    // the list is rewritten after every action; it is a few hundred bytes
    Timer {
        interval: 500
        running: win.active
        repeat: true
        onTriggered: win.load()
    }

    Shortcut {
        sequence: "Escape"
        onActivated: Qt.quit()
    }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: 12
        spacing: 10

        GridView {
            id: grid
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            cellWidth: 200
            cellHeight: 156
            model: win.moods

            delegate: ItemDelegate {
                width: grid.cellWidth - 8
                height: grid.cellHeight - 8
                highlighted: modelData.active
                onClicked: win.send("apply:" + modelData.name)

                contentItem: ColumnLayout {
                    spacing: 6

                    Rectangle {
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        radius: 4
                        clip: true
                        color: modelData.color || palette.base
                        border.width: modelData.active ? 2 : 0
                        border.color: palette.highlight

                        Image {
                            anchors.fill: parent
                            anchors.margins: parent.border.width
                            source: modelData.image
                            sourceSize.width: 360
                            fillMode: Image.PreserveAspectCrop
                            asynchronous: true
                        }
                    }

                    Label {
                        Layout.fillWidth: true
                        text: modelData.name
                        elide: Text.ElideRight
                        font.bold: modelData.active
                    }
                }
            }

            Label {
                anchors.centerIn: parent
                visible: grid.count === 0
                text: "まだ気分がありません。今の見た目に名前を付けて保存してください。"
                opacity: 0.7
            }
        }

        Label {
            Layout.fillWidth: true
            visible: win.message.length > 0
            text: win.message
            wrapMode: Text.Wrap
            color: palette.highlight
        }

        RowLayout {
            Layout.fillWidth: true

            TextField {
                id: name
                Layout.fillWidth: true
                placeholderText: "名前"
                onAccepted: save.clicked()
            }

            Button {
                id: save
                text: "今の見た目を保存"
                enabled: name.text.trim().length > 0
                onClicked: {
                    win.send("save:" + name.text.trim())
                    name.clear()
                }
            }

            Button {
                text: "元に戻す"
                onClicked: win.send("undo")
            }
        }
    }
}
