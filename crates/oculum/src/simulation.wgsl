// Longitudinal vessel cut, cortical activity map and illustrative field effects.
// 0 aspect, 1 chapter progress, 2 mechanism, 3 chapter, 4 marker x.
// Integral of smoothstep: slowing and recovering flow never runs backwards.
fn film_ramp(a:f32,b:f32,t:f32)->f32 {
    let u=clamp((t-a)/(b-a),0.0,1.0);
    return (b-a)*u*u*u*(1.0-0.5*u)+max(t-b,0.0);
}

fn film_vessel(uv:vec2f,t:f32,k:i32)->vec3f {
    let x=uv.x;
    let y=(uv.y-0.5)*2.0;
    let spasm=smoothstep(0.10,0.5,t)*(1.0-smoothstep(0.68,1.0,t));
    let local=exp(-pow(abs(x-0.5)*6.5,2.0));
    var constriction=0.0;
    if(k==1){constriction=spasm*0.76;}
    if(k==5){constriction=smoothstep(0.12,0.92,t)*0.82;}
    let lumen=0.36*(1.0-constriction*local)*(1.0+0.028*sin(44.0*t-4.0*x));
    let outer=0.53+0.01*sin(32.0*x+4.0*y);
    let d=abs(y);
    let fibres=0.5+0.5*sin(148.0*d+3.0*sin(34.0*x+6.0*d));
    var c=vec3f(0.047,0.057,0.076)+vec3f(0.12,0.035,0.028)*exp(-d*d*2.0);
    let wall=mix(vec3f(0.36,0.095,0.09),vec3f(0.94,0.51,0.36),0.38+0.18*fibres+0.23*sin(d*22.0));
    c=mix(c,wall,1.0-smoothstep(outer-0.008,outer,d));
    c+=vec3f(0.43,0.19,0.14)*exp(-abs(d-lumen)*64.0);
    if(k==5 && d>lumen && d<outer){
        let nucleus=length(fract(vec2f(27.0*x+sin(y*14.0),y*9.0))-0.5);
        c=mix(c,vec3f(0.74,0.52,0.94),local*constriction*(1.0-smoothstep(0.14,0.22,nucleus)));
    }
    if(d<lumen){
        let embolic=k==0 || k==4;
        // PAMM illustrates low perfusion without assuming a local stenosis.
        var block=select(constriction,smoothstep(0.31,0.44,t),embolic);
        var speed=t-film_ramp(0.31,0.44,t);
        if(k==1){speed=t-0.86*(film_ramp(0.10,0.5,t)-film_ramp(0.68,1.0,t));}
        if(k==5){speed=t-0.92*film_ramp(0.12,0.92,t);}
        if(k==3){
            block=0.82*smoothstep(0.1,0.7,t);
            speed=t-0.94*film_ramp(0.1,0.7,t);
        }
        let downstream=select(smoothstep(0.48,0.59,x),1.0,k==3);
        c=vec3f(0.25,0.016,0.027)*(1.0-0.55*block*downstream)*(1.0-0.7*d/lumen);
        // Flattened biconcave red cells passing the stenosis.
        let lanes=select(5,1,k==3);
        for(var i=0;i<lanes;i++){
            let a=f32(i);
            let pos=fract(x*5.0-speed*(5.0+0.3*a)+0.4*a+0.17*sin(a*7.0))-0.5;
            let q=select(vec2f(pos*4.3,(y/lumen-0.35*(a-2.0)-0.07*sin(8.0*x+a))*5.0),
                         vec2f(pos*2.7,y/lumen*1.25),k==3);
            let r=length(q);
            let disc=vec3f(0.85,0.105,0.08)*(0.63+0.40*exp(-pow(abs(r-0.64)*5.0,2.0))-0.22*q.y);
            c=mix(c,disc,(1.0-smoothstep(0.82,1.0,r))*(1.0-block*downstream)*smoothstep(0.05,0.22,lumen));
        }
        if(embolic){
            let q=vec2f((x-rune_param(4u))*15.0,y*2.85);
            let r=length(q)+0.035*sin(q.x*16.0)*sin(q.y*13.0);
            let texture=0.82+0.08*sin(q.y*29.0+sin(q.x*12.0))-0.32*r-0.19*q.y;
            c=mix(c,vec3f(1.0,0.78,0.41)*texture,1.0-smoothstep(0.96,1.02,r));
        }
    }
    return c;
}

@fragment
fn fs_main(in:RuneShaderIn)->@location(0) vec4f {
    let uv=in.uv;
    let t=rune_param(1u);
    let k=i32(rune_param(2u));
    let aspect=rune_param(0u);
    var c=vec3f(0.0);
    if(rune_param(3u)<2.0){
        if(k==6){
            let wave=uv.x-rune_param(4u);
            c=vec3f(0.12,0.08,0.10);
            for(var i=0;i<6;i++){
                let a=f32(i);
                let y=0.22+0.106*a+0.038*sin(12.0*uv.x+a*0.32);
                let net=abs(uv.y-y-0.02*sin(uv.x*56.0+a));
                let node=length(vec2f(fract(uv.x*12.0+a*0.29)-0.5,(uv.y-y)*22.0));
                c+=vec3f(0.34,0.20,0.19)*(exp(-net*75.0)+exp(-node*3.4));
            }
            c*=1.0-0.72*smoothstep(-0.4,-0.15,wave)*(1.0-smoothstep(-0.06,0.0,wave));
            c+=vec3f(1.0,0.7,0.18)*exp(-abs(wave+0.02*sin(uv.y*17.0))*29.0);
        }else{c=film_vessel(uv,t,k);}
    }else{
        // Keep both fields at the same scale, including on portrait screens.
        let right_eye=uv.x>=0.5;
        let span=min(0.48*aspect,0.94);
        let xy=vec2f((uv.x-select(0.25,0.75,right_eye))*aspect,uv.y-0.5)/span;
        c=rune_tex0(clamp(xy+0.5,vec2f(0.002),vec2f(0.998))).rgb;
        let loss=smoothstep(0.05,0.22,t);
        if(k==4 || k==5){
            c*=1.0-0.93*loss*smoothstep(-0.006,0.006,xy.x);
        }else if(k==6){
            let r=length(xy);
            let a=atan2(xy.y,xy.x+0.00001);
            let front=0.03*exp(3.35*t);
            let zone=smoothstep(0.0,0.025,xy.x);
            let band=abs(r-front-0.014*sin(a*42.0));
            c*=1.0-zone*0.65*smoothstep(front*0.35,front*0.55,r)*(1.0-smoothstep(front-0.02,front,r))*(1.0-smoothstep(0.8,0.94,t));
            c+=zone*vec3f(1.0,0.87,0.48)*exp(-band*104.0)*(0.78+0.22*sin(t*34.0));
        }else if(right_eye){
            let pos=select(vec2f(0.134,-0.06),vec2f(0.26,0.025),k==2);
            let r=length((xy-pos)*select(vec2f(1.,1.4),vec2f(1.,0.76),k==2));
            let radius=select(0.105,0.044,k==3);
            let env=select(loss,loss*(1.0-smoothstep(0.62,0.96,t)),k<2);
            c*=1.0-0.89*env*(1.0-smoothstep(radius*0.60,radius,r));
            if(k==1 || k==2){
                c+=vec3f(1.,0.85,0.43)*env*(1.0-smoothstep(0.32,0.80,t))*exp(-abs(r-radius)*140.0)*(0.62+0.26*sin(t*37.0));
            }
        }
        if(length(xy)<0.009){c=vec3f(0.99,0.82,0.4);}
        c=mix(c,vec3f(0.04,0.05,0.07),smoothstep(0.48,0.5,max(abs(xy.x),abs(xy.y))));
    }
    return rune_from_srgb(vec4f(clamp(c,vec3f(0.),vec3f(1.)),1.));
}
