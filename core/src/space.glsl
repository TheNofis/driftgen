// Body coordinates are in radii, +y down. All local effects fade before
// the edge of their footprint. No screen texture or previous frame needed.
vec2 dg_rotate(vec2 q, vec2 axis) {
    return vec2(dot(q,axis), dot(q,vec2(-axis.y,axis.x)));
}

float dg_lens(vec2 q) {
    float r2 = dot(q,q);
    return (1.0-smoothstep(4.0,25.0,r2)) / max(1.0,r2);
}

float dg_body(vec2 q, float px) {
    float edge = 0.65/max(px,1.0);
    return 1.0-smoothstep(1.0-edge,1.0+edge,length(q));
}

float dg_twinkle(vec2 p, vec2 period, vec2 salt, float t, float amount, float radius, float cellPx, float star) {
    vec2 h = dg_hash(floor(p),period,salt+8.41);
    if (star <= 0.0) return 0.0;
    // A soft halo and short diffraction spikes on the brightest points.
    vec2 center = 0.25 + 0.5*dg_hash(floor(p),period,salt);
    vec2 q = abs(fract(p)-center)/(radius*(0.32+0.68*h.y));
    float core = exp(-85.0*dot(q,q));
    float rays = exp(-65.0*min(q.x,q.y)-4.5*max(q.x,q.y));
    float detail = smoothstep(1.0,4.0,cellPx*radius);
    star = mix(star,star*0.16+(core*h.y+0.72*rays*smoothstep(0.5,0.8,h.y))*smoothstep(0.0,0.12,star),detail);
    float turns = 512.0 + floor(650.0*h.x);
    return star*(1.0 - amount * (0.5+0.5*sin(6.2831853*(h.y+turns*(t/4096.0)))));
}

float dg_photon(vec2 q, float px, float t, float speed) {
    float d = abs(length(q)-1.0);
    if (d > 0.55) return 0.0;
    float w = max(0.014, 0.9/max(px,1.0));
    // Rotate a broad highlight along the rim without moving its silhouette.
    float phase = 6.2831853 * fract((t/4096.0)*floor(128.0*speed+0.5));
    float sweep = dot(q,vec2(cos(phase),sin(phase)));
    float pulse = 1.0 + 0.065*sin(2.0*phase) + 0.14*sweep;
    return (0.78*exp(-d/w) + 0.36*exp(-d*11.0)*pulse) * pulse
        * (1.0-smoothstep(0.4,0.55,d));
}

// Sample two overlapping 32s tracks to bound shear even after hours of
// rotation. The angular texture wraps around the seam of the projected disk.
float dg_gas(float r, float theta, float t, float speed, vec2 salt, float px) {
    float turns = speed * 0.044 * inversesqrt(r*r*r);
    float a = fract(t/32.0), b = fract(a+0.5);
    vec2 uv = vec2(8.0*theta, r*4.5);
    // Carry the gas inward as it orbits. Both tracks sample the same
    // turbulence used for the luminous knots and the fine plasma filaments.
    vec2 flow = vec2(8.0*32.0*turns, -1.6*abs(speed)/r);
    vec2 period = vec2(8.0,128.0);
    float n = mix(dg_noise(uv-(a-0.5)*flow,period,salt),
                  dg_noise(uv-(b-0.5)*flow,period,salt),
                  smoothstep(0.0,0.5,abs(a-0.5)));
    n *= smoothstep(3.0,13.0,px);
    // Integer turns close the angle seam and the 4096 s clock. A pair of
    // spiral fronts transports light from the outer lanes towards the rim.
    float phase = fract((t/4096.0)*floor(256.0*speed+0.5));
    float front = sin(6.2831853*(2.0*theta-phase)-5.4*r+2.4*n);
    float knot = smoothstep(0.50,1.0,front)*smoothstep(-0.15,0.35,n);
    float bands = sin(39.0*r+3.0*n+front) + 0.55*sin(72.0*r+5.0*n+front)*smoothstep(25.0,45.0,px);
    return 0.86 + 0.68*n + 0.12*front + 0.36*knot + 0.105*bands*smoothstep(12.0,28.0,px);
}

float dg_disk(vec2 q, float px, float t, float speed, vec2 salt) {
    vec2 d = abs(q);
    if (d.x > 4.85 || d.y > 1.95) return 0.0;
    // Near side crosses the shadow. The far side appears above the hole,
    // with a fainter compressed secondary image below it.
    float beam = 1.0 - 0.32*clamp(q.x*0.55,-1.0,1.0);
    float light = 0.0;
    vec2 plane = vec2(q.x,q.y*8.0);
    float r = length(plane);
    if (r > 1.38 && r < 4.85) {
        float nearSide = smoothstep(-0.035,0.065,q.y);
        float visible = mix(smoothstep(1.1,1.95,d.x),1.0,nearSide);
        float profile = smoothstep(1.38,1.72,r) * (1.0-smoothstep(1.7,4.85,r));
        light = visible*profile*dg_gas(r,atan(plane.y,plane.x)/6.2831853,t,speed,salt,px*r/max(r,8.0*abs(plane.y)));
    }
    float upper = 1.0-smoothstep(-0.15,0.15,q.y);
    float arc = length(vec2(q.x*(0.8+0.16*smoothstep(0.0,0.75,d.y)), q.y));
    float orbit = 1.45 + (arc-1.025)*mix(12.0,4.8,upper);
    if (orbit > 1.45 && orbit < 4.85) {
        float fade = smoothstep(1.45,1.65,orbit)*(1.0-smoothstep(1.7,4.85,orbit));
        light += mix(0.36,0.91,upper)*fade*dg_gas(orbit,atan(d.y,q.x)/6.2831853,t,speed,salt,px/mix(12.0,4.8,upper));
    }
    float haze = exp(-3.9*d.y) * (1.0-smoothstep(1.1,4.85,d.x)) * smoothstep(0.93,1.6,d.x);
    return clamp(beam*(light*0.84 + haze*0.26),0.0,1.0);
}

float dg_air(vec2 q, vec2 sun) {
    float r = length(q);
    if (r < 0.87 || r > 1.5) return 0.0;
    float lit = smoothstep(-0.5,1.0,dot(q,sun)/r);
    float d = abs(r-1.0);
    return (0.04+0.96*lit)*(0.66*exp(-d*65.0)+0.34*exp(-d*9.0))
        * smoothstep(0.87,1.0,r)*(1.0-smoothstep(1.34,1.5,r));
}

float dg_rings(vec2 q, float px) {
    if (abs(q.x)>2.15 || abs(q.y)>0.52) return 0.0;
    if (q.y < 0.0 && dot(q,q)<1.0) return 0.0;
    float r = length(vec2(q.x,q.y*4.3));
    float mask = smoothstep(1.21,1.29,r)*(1.0-smoothstep(1.93,2.14,r));
    float radialPx = px*r/max(0.001,max(r,abs(q.y)*18.49));
    float stripes = 0.63 + 0.11*sin(33.0*r)*smoothstep(11.0,23.0,radialPx)
        + 0.14*sin(94.0*r)*smoothstep(31.0,69.0,radialPx)
        + 0.12*sin(163.0*r)*smoothstep(54.0,101.0,radialPx);
    float gap = smoothstep(0.013,0.044,abs(r-1.78));
    return mask*stripes*gap*(0.6+0.4*smoothstep(1.35,1.6,r));
}

float dg_planet(vec2 q, float px, vec2 axis, vec2 sun, float t, float speed, vec2 salt, bool rocky) {
    float r2 = dot(q,q);
    if (r2 > 1.0) return 0.0;
    float z = sqrt(max(0.0,1.0-r2));
    float diffuse = dot(q,sun)-0.32*z;
    vec2 local = dg_rotate(q,axis);
    float u = atan(local.x,max(0.0001,z))/6.2831853 - floor(speed*12.0+0.5)*(t/4096.0);
    float v = local.y + 0.13*z;
    vec2 uv = vec2(u*16.0,v*12.0);
    if (rocky) uv = vec2(u*48.0,local.y*7.0);
    float n = dg_fbm(uv,vec2(rocky ? 48.0 : 16.0),salt,3,px/(rocky ? 7.0 : 12.0));
    float albedo;
    if (rocky) {
        albedo = 0.31 + 0.9*n + 0.14*sin(16.0*n);
    } else {
        float bands = v*25.0 + n*1.9;
        float wisps = sin(4.0*bands+2.0*sin(1.5*bands));
        albedo = 0.67+0.13*sin(bands)+0.12*wisps*smoothstep(30.0,100.0,px)+0.23*n;
    }
    float rim = (1.0-z)*(1.0-z);
    return clamp(albedo*(0.065+0.84*smoothstep(-0.19,1.0,diffuse)) + 0.15*rim,0.0,1.0);
}
