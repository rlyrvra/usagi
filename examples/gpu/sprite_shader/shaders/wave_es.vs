#version 100

// ES twin of wave.vs (see that file for the notes).
attribute vec3 vertexPosition;
attribute vec2 vertexTexCoord;
attribute vec4 vertexColor;
uniform mat4 mvp;
uniform float u_time;
uniform float u_strength;

varying vec2 fragTexCoord;
varying vec4 fragColor;

void main() {
    fragTexCoord = vertexTexCoord;
    fragColor = vertexColor;
    float sway = sin(u_time * 4.0 + vertexPosition.y * 0.22) * (1.5 + u_strength * 5.0);
    gl_Position = mvp * vec4(vertexPosition.x + sway, vertexPosition.y, vertexPosition.z, 1.0);
}
