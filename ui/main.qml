import QtQuick
import QtQuick.Shapes

Window {
    id: win
    visible: true
    visibility: Window.FullScreen
    flags: Qt.FramelessWindowHint
    color: "transparent"
    title: "OMG Theme Switcher"

    property var moods: []
    property string message: ""
    property string raw: ""
    property int current: 0
    // "" | "save" | "rename"
    property string input: ""
    property string renaming: ""
    property int armed: -1
    property bool closing: false
    property var made: ({})

    readonly property int count: moods.length + 1
    readonly property bool onNew: current === moods.length
    readonly property color accent: palette.highlight
    readonly property real cardH: Math.round(height * 0.5)
    readonly property real skew: Math.round(cardH * 0.2)
    readonly property real slim: skew + Math.round(cardH * 0.11)
    readonly property real wide: Math.round(cardH * 1.15)
    readonly property real gap: Math.round(cardH * 0.025)

    function load() {
        const x = new XMLHttpRequest()
        x.open("GET", Qt.resolvedUrl("moods.json"), false)
        x.send()
        if (!x.responseText || x.responseText === raw)
            return
        const first = raw === ""
        const was = onNew ? "" : (moods[current] || {}).name
        raw = x.responseText
        const doc = JSON.parse(raw)
        moods = doc.moods
        message = doc.message
        const at = first ? moods.findIndex(m => m.active) : moods.findIndex(m => m.name === was)
        if (at >= 0)
            current = at
        current = Math.max(0, Math.min(current, moods.length))
        armed = -1
        maker.next()
    }

    function send(cmd) {
        console.info("omg:" + cmd)
    }

    function close() {
        if (closing)
            return
        closing = true
        outro.start()
    }

    function move(d) {
        current = (current + d + count) % count
        armed = -1
    }

    function pick(stay) {
        if (onNew) {
            // it restarts plasmashell and replaces the panels, so ask once more
            if (armed !== current) {
                armed = current
                message = "もう一度 Enter で、今の見た目とパネルを保存してすべて初期状態に戻す"
                return
            }
            send("reset")
            close()
            return
        }
        send("apply:" + moods[current].name)
        pulse.restart()
        if (!stay)
            closeLater.start()
    }

    function startInput(kind) {
        if (kind === "rename" && onNew)
            return
        input = kind
        renaming = kind === "rename" ? moods[current].name : ""
        field.text = renaming
        field.selectAll()
        field.forceActiveFocus()
    }

    function finishInput() {
        const n = field.text.trim()
        if (n && input === "save")
            send("save:" + n)
        else if (n && input === "rename" && n !== renaming)
            send("rename:" + renaming + "\t" + n)
        input = ""
    }

    function remove() {
        if (onNew)
            return
        if (armed !== current) {
            armed = current
            message = "もう一度 Delete で「" + moods[current].name + "」を削除"
            return
        }
        send("delete:" + moods[current].name)
        armed = -1
    }

    function source(m) {
        if (m.ready || made[m.thumb])
            return "file://" + m.thumb
        return m.image
    }

    // the slanted edges of neighbours stay parallel, so each card starts
    // skew to the left of where the previous one ended
    function cardX(i) {
        return i * (slim - skew + gap) + (i > current ? wide - slim : 0)
    }

    Component.onCompleted: {
        load()
        intro.start()
    }

    Timer {
        interval: 400
        running: !win.closing
        repeat: true
        onTriggered: win.load()
    }

    Timer {
        id: closeLater
        interval: 160
        onTriggered: win.close()
    }

    // Writes a small copy of each picture that has none yet, one at a time,
    // so the next opening never decodes the full size files.
    Item {
        id: maker
        x: -width - 10
        width: shot.implicitWidth
        height: shot.implicitHeight
        property var job: null

        function next() {
            if (job)
                return
            const m = win.moods.find(m => m.thumb && !m.ready && !win.made[m.thumb] && m.image)
            if (!m)
                return
            job = m
            shot.source = m.image
        }

        function done() {
            const made = win.made
            made[job.thumb] = true
            win.made = made
            job = null
            shot.source = ""
            next()
        }

        Image {
            id: shot
            sourceSize.height: 420
            asynchronous: true
            cache: false
            onStatusChanged: {
                if (status === Image.Ready) {
                    const path = maker.job.thumb
                    maker.grabToImage(r => {
                        r.saveToFile(path)
                        maker.done()
                    })
                } else if (status === Image.Error) {
                    maker.done()
                }
            }
        }
    }

    Item {
        id: stage
        anchors.fill: parent
        opacity: 0

        Rectangle {
            anchors.fill: parent
            color: "#0b0d11"
            opacity: 0.92
        }

        MouseArea {
            anchors.fill: parent
            onClicked: win.input === "" ? win.close() : win.input = ""
            onWheel: w => win.input === "" && win.move(w.angleDelta.y + w.angleDelta.x > 0 ? -1 : 1)
        }

        Item {
            id: keys
            anchors.fill: parent
            focus: win.input === ""

            Keys.onPressed: e => {
                // a held key repeats only for moving through the cards
                const moving = [Qt.Key_Left, Qt.Key_Right, Qt.Key_H, Qt.Key_L, Qt.Key_Tab, Qt.Key_Backtab].includes(e.key)
                if (e.isAutoRepeat && !moving) {
                    e.accepted = true
                    return
                }
                const ctrl = e.modifiers & Qt.ControlModifier
                if (ctrl && e.key === Qt.Key_Z) {
                    win.send("undo")
                } else if (ctrl && e.key === Qt.Key_S) {
                    win.startInput("save")
                } else if (e.key === Qt.Key_F2) {
                    win.startInput("rename")
                } else if (e.key === Qt.Key_Delete) {
                    win.remove()
                } else if (e.key === Qt.Key_Left || e.key === Qt.Key_H || e.key === Qt.Key_Backtab) {
                    win.move(-1)
                } else if (e.key === Qt.Key_Right || e.key === Qt.Key_L || e.key === Qt.Key_Tab) {
                    win.move(1)
                } else if (e.key === Qt.Key_Home) {
                    win.current = 0
                } else if (e.key === Qt.Key_End) {
                    win.current = win.moods.length
                } else if (e.key === Qt.Key_Return || e.key === Qt.Key_Enter) {
                    win.pick(false)
                } else if (e.key === Qt.Key_Space) {
                    win.pick(true)
                } else if (e.key === Qt.Key_Escape || e.key === Qt.Key_Q) {
                    win.close()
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
            Behavior on x { NumberAnimation { duration: 280; easing.type: Easing.OutCubic } }

            Repeater {
                model: win.count

                delegate: Item {
                    id: card
                    required property int index
                    readonly property bool plus: index === win.moods.length
                    // empty object while the list shrinks under the delegate
                    readonly property var m: plus ? null : (win.moods[index] || ({}))
                    readonly property bool sel: index === win.current
                    readonly property bool doomed: win.armed === index
                    property real enter: 0

                    x: win.cardX(index)
                    width: sel ? win.wide : win.slim
                    height: win.cardH
                    z: sel ? 1 : 0
                    opacity: (sel ? 1 : 0.5) * enter
                    transform: Translate { y: (1 - card.enter) * win.cardH * 0.12 }
                    Behavior on x { NumberAnimation { duration: 280; easing.type: Easing.OutCubic } }
                    Behavior on width { NumberAnimation { duration: 280; easing.type: Easing.OutCubic } }

                    SequentialAnimation on enter {
                        running: true
                        PauseAnimation { duration: 60 + Math.min(card.index, 12) * 28 }
                        NumberAnimation { to: 1; duration: 320; easing.type: Easing.OutCubic }
                    }

                    Image {
                        id: thumb
                        visible: false
                        width: win.wide
                        height: win.cardH
                        source: card.m && card.m.name ? win.source(card.m) : ""
                        sourceSize.height: win.cardH
                        fillMode: Image.PreserveAspectCrop
                        asynchronous: true
                    }

                    Shape {
                        anchors.fill: parent
                        preferredRendererType: Shape.CurveRenderer
                        scale: card.sel && pulse.running ? pulse.k : 1

                        ShapePath {
                            strokeWidth: card.sel ? 3 : (card.plus ? 2 : 0)
                            strokeColor: card.doomed ? "#e5484d" : card.sel ? win.accent : card.plus ? "#3a404c" : "transparent"
                            strokeStyle: card.plus && !card.sel ? ShapePath.DashLine : ShapePath.SolidLine
                            dashPattern: [3, 3]
                            fillColor: card.plus ? "#12151b" : (card.m.color || "#1c2028")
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
                        visible: card.plus || (card.sel && thumb.status !== Image.Ready)
                        text: card.plus ? "+" : (card.m.name || " ").charAt(0).toUpperCase()
                        color: card.plus && card.sel ? win.accent : "#d8dde6"
                        opacity: card.plus && !card.sel ? 0.5 : 0.7
                        font.pixelSize: win.cardH * (card.plus ? 0.16 : 0.2)
                        font.weight: Font.Light
                    }

                    // on screen right now
                    Rectangle {
                        visible: !card.plus && card.m.active === true
                        width: win.cardH * 0.025
                        height: width
                        radius: width / 2
                        color: win.accent
                        x: card.width / 2 + win.skew / 2 - width / 2
                        y: -height * 2.5
                    }

                    MouseArea {
                        anchors.fill: parent
                        enabled: win.input === ""
                        onClicked: card.sel ? win.pick(false) : win.current = card.index
                    }
                }
            }
        }

        // arrows in the empty space at both sides
        Repeater {
            model: [-1, 1]

            delegate: Text {
                id: arrow
                required property int modelData
                text: modelData < 0 ? "‹" : "›"
                color: arrowArea.containsMouse ? win.accent : "#5b6370"
                font.pixelSize: win.cardH * 0.16
                font.weight: Font.Light
                y: strip.y + (win.cardH - height) / 2
                x: modelData < 0 ? win.width * 0.06 : win.width * 0.94 - width
                Behavior on color { ColorAnimation { duration: 120 } }

                MouseArea {
                    id: arrowArea
                    anchors.fill: parent
                    anchors.margins: -win.cardH * 0.05
                    hoverEnabled: true
                    enabled: win.input === ""
                    onClicked: win.move(arrow.modelData)
                }
            }
        }

        Column {
            anchors.horizontalCenter: parent.horizontalCenter
            y: strip.y + win.cardH + win.cardH * 0.08
            spacing: win.cardH * 0.02

            Text {
                anchors.horizontalCenter: parent.horizontalCenter
                text: win.onNew ? "まっさらから始める" : win.moods[win.current].name
                color: "#eef1f5"
                font.pixelSize: win.cardH * 0.075
                font.bold: true
            }

            Text {
                anchors.horizontalCenter: parent.horizontalCenter
                text: {
                    if (win.onNew)
                        return "今の見た目とパネルを保存して、すべて初期状態に戻す"
                    return (win.current + 1) + " / " + win.moods.length
                }
                color: "#8b94a3"
                font.pixelSize: win.cardH * 0.032
            }
        }

        Item {
            id: box
            visible: win.input !== ""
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
                selectionColor: win.accent
                font.pixelSize: parent.height * 0.42
                clip: true

                Text {
                    anchors.verticalCenter: parent.verticalCenter
                    visible: !field.text
                    text: win.input === "rename" ? "新しい名前" : "今の見た目の名前"
                    color: "#6b7482"
                    font: field.font
                }

                Keys.onReturnPressed: win.finishInput()
                Keys.onEnterPressed: win.finishInput()
                Keys.onEscapePressed: win.input = ""
            }
        }

        Text {
            anchors.horizontalCenter: parent.horizontalCenter
            anchors.bottom: hints.top
            anchors.bottomMargin: win.cardH * 0.03
            visible: win.message.length > 0
            text: win.message
            color: win.armed >= 0 ? "#e5484d" : win.accent
            font.pixelSize: win.cardH * 0.03
        }

        Text {
            id: hints
            anchors.horizontalCenter: parent.horizontalCenter
            anchors.bottom: parent.bottom
            anchors.bottomMargin: win.cardH * 0.08
            text: "←→ 選ぶ    Enter 適用    Space 試す    Ctrl+Z 戻す    Ctrl+S 保存    F2 名前    Del 削除    Esc 閉じる"
            color: "#6b7482"
            font.pixelSize: win.cardH * 0.028
        }
    }

    NumberAnimation {
        id: intro
        target: stage
        property: "opacity"
        to: 1
        duration: 180
        easing.type: Easing.OutQuad
    }

    SequentialAnimation {
        id: outro
        NumberAnimation { target: stage; property: "opacity"; to: 0; duration: 150; easing.type: Easing.InQuad }
        ScriptAction { script: Qt.quit() }
    }

    // a short bump on the card that was applied
    SequentialAnimation {
        id: pulse
        property real k: 1
        NumberAnimation { target: pulse; property: "k"; to: 1.04; duration: 90; easing.type: Easing.OutQuad }
        NumberAnimation { target: pulse; property: "k"; to: 1; duration: 200; easing.type: Easing.OutBack }
    }
}
