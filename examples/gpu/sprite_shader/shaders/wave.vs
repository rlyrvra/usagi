#version 330

// The wave VERTEX stage: displaces the quad GEOMETRY in game pixels, so the
// wobble is visible even on flat rects (a UV-only sway cannot show on a
// uniform-color quad - the sampled texels are identical). The sway keys on
// the vertex y so the whole column snakes instead of sliding sideways.
in vec3 vertexPosition;
in vec2 vertexTexCoord;
in vec4 vertexColor;
uniform mat4 mvp;
uniform float u_time;
uniform float u_strength;

out vec2 fragTexCoord;
out vec4 fragColor;

void main() {
    fragTexCoord = vertexTexCoord;
    fragColor = vertexColor;
    float sway = sin(u_time * 4.0 + vertexPosition.y * 0.22) * (1.5 + u_strength * 5.0);
    gl_Position = mvp * vec4(vertexPosition.x + sway, vertexPosition.y, vertexPosition.z, 1.0);
}
