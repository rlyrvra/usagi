#version 100

precision mediump float;

varying vec2 fragTexCoord;
varying vec4 fragColor;

uniform sampler2D texture0;
uniform float u_time;

void main() {
    vec4 src = texture2D(texture0, fragTexCoord);
    float wobble = sin(u_time * 2.0 + fragTexCoord.y * 8.0) * 0.03;
    gl_FragColor = vec4(src.rgb + wobble, src.a) * fragColor;
}
