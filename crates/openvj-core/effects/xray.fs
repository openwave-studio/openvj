/*{
    "DESCRIPTION": "Follows a face and draws a glowing skull, brain and muscles over it, after X-Ray Mirror by Hashem Al-Ghaili",
    "CREDIT": "openVJ, after X-Ray Mirror by Hashem Al-Ghaili. Anatomy models: BodyParts3D, © The Database Center for Life Science",
    "ISFVSN": "2",
    "CATEGORIES": ["Stylize"],
    "OPENVJ": {"ID": "xray", "NAME": "X-Ray"},
    "INPUTS": [
        {"NAME": "inputImage", "TYPE": "image"},
        {"NAME": "skull", "LABEL": "Skull", "TYPE": "bool", "DEFAULT": true},
        {"NAME": "brain", "LABEL": "Brain", "TYPE": "bool", "DEFAULT": true},
        {"NAME": "muscles", "LABEL": "Muscles", "TYPE": "bool", "DEFAULT": false},
        {"NAME": "eyes", "LABEL": "Eyes", "TYPE": "bool", "DEFAULT": true},
        {"NAME": "outline", "LABEL": "Head outline", "TYPE": "bool", "DEFAULT": true},
        {"NAME": "brightness", "LABEL": "Brightness", "TYPE": "float", "MIN": 0, "MAX": 300, "DEFAULT": 100, "UNIT": "%"},
        {"NAME": "real", "LABEL": "Real me", "TYPE": "float", "MIN": 0, "MAX": 100, "DEFAULT": 12, "UNIT": "%"},
        {"NAME": "feather", "LABEL": "Feather", "TYPE": "float", "MIN": 0, "MAX": 100, "DEFAULT": 20, "UNIT": "%"},
        {"NAME": "size", "LABEL": "Size", "TYPE": "float", "MIN": 70, "MAX": 140, "DEFAULT": 100, "UNIT": "%"},
        {"NAME": "beat_glow", "LABEL": "Beat glow", "TYPE": "float", "MIN": 0, "MAX": 100, "DEFAULT": 60, "UNIT": "%"},
        {"NAME": "bass_glow", "LABEL": "Bass glow", "TYPE": "float", "MIN": 0, "MAX": 100, "DEFAULT": 30, "UNIT": "%"},
        {"NAME": "throb", "LABEL": "Throb", "TYPE": "float", "MIN": 0, "MAX": 100, "DEFAULT": 30, "UNIT": "%"}
    ]
}*/

// The renderer draws X-Ray natively (openvj-render/src/xray.rs). This body only runs if
// that can't happen, and passes the picture through.

void main() {
    gl_FragColor = IMG_THIS_PIXEL(inputImage);
}
