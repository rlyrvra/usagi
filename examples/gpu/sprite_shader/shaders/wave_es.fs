#version 100

precision mediump float;

varying vec2 fragTexCoord;
varying vec4 fragColor;

uniform sampler2D texture0;
uniform float u_time;
uniform float u_strength;

void main() {
    float sway = sin(u_time * 3.0 + fragTexCoord.y * 9.0) * (0.006 + u_strength * 0.02);
    vec2 uv = fragTexCoord + vec2(sway, 0.0);
    gl_FragColor = texture2D(texture0, uv) * fragColor;
}
