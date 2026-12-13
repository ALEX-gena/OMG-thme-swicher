import QtQuick
import QtQuick.Shapes

Window {
    id: win
    visible: true
    visibility: Window.FullScreen
    flags: Qt.FramelessWindowHint
    color: "#eb0b0d11"
    title: "OMG Theme Switcher"

    property var moods: []
    property string message: ""
    property string raw: ""
    property int current: 0
    property bool naming: false

    readonly property color accent: palette.highlight
    readonly property real cardH: Math.round(height * 0.5)
    readonly property real slim: skew + Math.round(cardH * 0.11)
    readonly property real wide: Math.round(cardH * 1.15)
    readonly property real skew: Math.round(cardH * 0.2)
    readonly property real gap: Math.round(cardH * 0.025)

    function load() {
        const x = new XMLHttpRequest()
        x.open("GET", Qt.resolvedUrl("moods.json"), false)
        x.send()
        if (!x.responseText || x.responseText === raw)
            return
        const first = raw === ""
        raw = x.responseText
        const doc = JSON.parse(raw)
        moods = doc.moods
        message = doc.message
        if (first) {
            const on = moods.findIndex(m => m.active)
            current = on < 0 ? 0 : on
        }
        current = Math.max(0, Math.min(current, moods.length - 1))
    }

    function send(cmd) {
        console.info("omg:" + cmd)
    }

    function move(d) {
        if (moods.length)
            current = (current + d + moods.length) % moods.length
    }

    function pick(close) {
        if (!moods.length)
            return
        send("apply:" + moods[current].name)
        if (close)
            Qt.quit()
    }

    // the slanted edges of neighbours stay parallel, so each card starts
    // skew to the left of where the previous one ended
    function cardX(i) {
        return i * (slim - skew + gap) + (i > current ? wide - slim : 0)
    }

    Component.onCompleted: load()

    Timer {
        interval: 400
        running: true
        repeat: true
        onTriggered: win.load()
    }

    MouseArea {
        anchors.fill: parent
        onClicked: Qt.quit()
        onWheel: w => win.move(w.angleDelta.y + w.angleDelta.x > 0 ? -1 : 1)
    }

    Item {
        id: keys
        anchors.fill: parent
        focus: !win.naming

        Keys.onPressed: e => {
            const ctrl = e.modifiers & Qt.ControlModifier
            if (ctrl && e.key === Qt.Key_Z) {
                win.send("undo")
            } else if (ctrl && e.key === Qt.Key_S) {
                win.naming = true
                field.text = ""
                field.forceActiveFocus()
            } else if (e.key === Qt.Key_Left || e.key === Qt.Key_H || e.key === Qt.Key_Backtab) {
                win.move(-1)
            } else if (e.key === Qt.Key_Right || e.key === Qt.Key_L || e.key === Qt.Key_Tab) {
                win.move(1)
            } else if (e.key === Qt.Key_Home) {
                win.current = 0
            } else if (e.key === Qt.Key_End) {
                win.current = Math.max(0, win.moods.length - 1)
            } else if (e.key === Qt.Key_Return || e.key === Qt.Key_Enter) {
                win.pick(true)
            } else if (e.key === Qt.Key_Space) {
                win.pick(false)
            } else if (e.key === Qt.Key_Escape || e.key === Qt.Key_Q) {
                Qt.quit()
            } else {
                return
            }
            e.accepted = true
        }
    }

    Item {
        id: strip
        y: Math.round((win.height - win.cardH) / 2) - win.cardH * 0.06
        height: win.cardH
        x: Math.round(win.width / 2 - win.cardX(win.current) - win.wide / 2)
        Behavior on x { NumberAnimation { duration: 260; easing.type: Easing.OutCubic } }

        Repeater {
            model: win.moods

            delegate: Item {
                id: card
                required property var modelData
                required property int index
                readonly property bool sel: index === win.current

                x: win.cardX(index)
                width: sel ? win.wide : win.slim
                height: win.cardH
                z: sel ? 1 : 0
                opacity: sel ? 1 : 0.5
                Behavior on x { NumberAnimation { duration: 260; easing.type: Easing.OutCubic } }
                Behavior on width { NumberAnimation { duration: 260; easing.type: Easing.OutCubic } }
                Behavior on opacity { NumberAnimation { duration: 200 } }

                Image {
                    id: thumb
                    visible: false
                    width: win.wide
                    height: win.cardH
                    source: card.modelData.image
                    sourceSize.height: win.cardH
                    fillMode: Image.PreserveAspectCrop
                    asynchronous: true
                }

                Shape {
                    anchors.fill: parent
                    preferredRendererType: Shape.CurveRenderer

                    ShapePath {
                        strokeWidth: card.sel ? 3 : 0
                        strokeColor: card.sel ? win.accent : "transparent"
                        fillColor: card.modelData.color || "#1c2028"
                        fillItem: thumb.status === Image.Ready ? thumb : null
                        // keep the middle of the picture under a slim card
                        fillTransform: PlanarTransform.fromTranslate((card.width - win.wide) / 2, 0)
                        PathPolyline {
                            path: [
                                Qt.point(win.skew, 0),
                                Qt.point(card.width, 0),
                                Qt.point(card.width - win.skew, card.height),
                                Qt.point(0, card.height),
                                Qt.point(win.skew, 0)
                            ]
                        }
                    }
                }

                Text {
                    anchors.centerIn: parent
                    visible: card.sel && thumb.status !== Image.Ready
                    text: card.modelData.name.charAt(0).toUpperCase()
                    color: "#d8dde6"
                    opacity: 0.6
                    font.pixelSize: win.cardH * 0.2
                    font.bold: true
                }

                // on screen right now
                Rectangle {
                    visible: card.modelData.active
                    width: win.cardH * 0.025
                    height: width
                    radius: width / 2
                    color: win.accent
                    x: card.width / 2 + win.skew / 2 - width / 2
                    y: -height * 2.5
                }

                MouseArea {
                    anchors.fill: parent
                    onClicked: card.sel ? win.pick(true) : win.current = card.index
                }
            }
        }
    }

    Column {
        anchors.horizontalCenter: parent.horizontalCenter
        y: strip.y + win.cardH + win.cardH * 0.08
        spacing: win.cardH * 0.02

        Text {
            anchors.horizontalCenter: parent.horizontalCenter
            text: win.moods.length ? win.moods[win.current].name : "まだ気分がありません"
            color: "#eef1f5"
            font.pixelSize: win.cardH * 0.075
            font.bold: true
        }

        Text {
            anchors.horizontalCenter: parent.horizontalCenter
            text: win.moods.length ? (win.current + 1) + " / " + win.moods.length : "Ctrl+S で今の見た目を保存"
            color: "#8b94a3"
            font.pixelSize: win.cardH * 0.032
        }
    }

    Item {
        id: box
        visible: win.naming
        anchors.horizontalCenter: parent.horizontalCenter
        y: strip.y - height - win.cardH * 0.1
        width: win.cardH * 0.9
        height: win.cardH * 0.1

        Shape {
            anchors.fill: parent
            ShapePath {
                strokeWidth: 2
                strokeColor: win.accent
                fillColor: "#161a21"
                PathPolyline {
                    path: [
                        Qt.point(box.height * 0.4, 0), Qt.point(box.width, 0),
                        Qt.point(box.width - box.height * 0.4, box.height), Qt.point(0, box.height),
                        Qt.point(box.height * 0.4, 0)
                    ]
                }
            }
        }

        TextInput {
            id: field
            anchors.fill: parent
            anchors.leftMargin: parent.height * 0.7
            anchors.rightMargin: parent.height * 0.7
            verticalAlignment: TextInput.AlignVCenter
            color: "#eef1f5"
            font.pixelSize: parent.height * 0.42
            clip: true

            Text {
                anchors.verticalCenter: parent.verticalCenter
                visible: !field.text
                text: "今の見た目の名前"
                color: "#6b7482"
                font: field.font
            }

            function done() {
                const n = text.trim()
                if (n)
                    win.send("save:" + n)
                win.naming = false
            }

            Keys.onReturnPressed: done()
            Keys.onEnterPressed: done()
            Keys.onEscapePressed: win.naming = false
        }
    }

    Text {
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.bottom: hints.top
        anchors.bottomMargin: win.cardH * 0.03
        visible: win.message.length > 0
        text: win.message
        color: win.accent
        font.pixelSize: win.cardH * 0.03
    }

    Text {
        id: hints
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.bottom: parent.bottom
        anchors.bottomMargin: win.cardH * 0.08
        text: "←→  選ぶ      Enter  適用      Space  試す      Ctrl+Z  戻す      Ctrl+S  保存      Esc  閉じる"
        color: "#6b7482"
        font.pixelSize: win.cardH * 0.028
    }
}
