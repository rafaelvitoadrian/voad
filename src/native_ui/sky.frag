#version 330 core
in vec2 uv;
out vec4 color;
uniform sampler2D sky;
uniform vec4 panel;
uniform vec4 view;
uniform vec3 tint;
void main() {
    vec2 size = panel.zw;
    vec2 p = (uv - 0.5) * size;
    vec2 q = abs(p) - size * 0.5 + view.z;
    float depth = view.z - length(max(q,0.)) - min(max(q.x,q.y),0.);
    if (depth < 0.) discard;
    vec2 normal = sign(p) * normalize(max(q,0.) + vec2(0.001));
    float edge = 1. - smoothstep(0., 13., depth);
    vec2 shift = normal * (edge * (11. + 15. * sin(depth * .35)));
    vec2 at = clamp((panel.xy + uv * size - shift) / view.xy,0.,1.);
    at.y = view.w + at.y * .498;
    vec2 d = vec2(8.,4.)/view.xy;
    vec3 bg = texture(sky,at).rgb;
    vec3 soft = (texture(sky,at+d).rgb + texture(sky,at-d).rgb +
        texture(sky,at+vec2(d.x,-d.y)).rgb + texture(sky,at+vec2(-d.x,d.y)).rgb) * .25;
    float dark = step(.25,view.w);
    vec3 glass = mix(mix(soft,bg,.28),tint, mix(.71,.80,dark));
    float rim = 1.-smoothstep(0.,1.7,depth);
    float light = .5+.5*dot(normal,vec2(-.55,-.83));
    glass = mix(glass, bg, .54 * edge);
    glass += (rim*.57 + edge*.12) * (.26+.74*light);
    color = vec4(glass,1.);
}
