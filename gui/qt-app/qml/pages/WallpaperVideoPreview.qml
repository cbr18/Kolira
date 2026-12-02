import QtQuick
import QtQuick.Controls
import QtMultimedia

Item {
    id: preview
    property url media

    VideoOutput {
        id: output
        anchors.fill: parent
    }

    MediaPlayer {
        id: player
        source: preview.media
        videoOutput: output
        autoPlay: true
        loops: MediaPlayer.Infinite
    }

    Label {
        anchors.centerIn: parent
        visible: player.error !== MediaPlayer.NoError
        text: qsTr("Video preview unavailable")
    }
}
