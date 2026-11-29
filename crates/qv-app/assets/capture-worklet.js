// SPDX-License-Identifier: AGPL-3.0-or-later
// In-app capture (plan 0075): copies the microphone's samples (one channel)
// to the page on the audio thread, in blocks of 2048, for the AudioEncoder
// of engines without MediaStreamTrackProcessor (WebKitGTK). Nothing is
// played; the page zeroes each block once encoded.
class QvCaptureTap extends AudioWorkletProcessor{
    constructor(){super();this.block=new Float32Array(2048);this.used=0;}
    process(inputs){
        const channel=inputs[0]&&inputs[0][0];
        if(!channel)return true;
        let at=0;
        while(at<channel.length){
            const n=Math.min(channel.length-at,this.block.length-this.used);
            this.block.set(channel.subarray(at,at+n),this.used);
            this.used+=n;at+=n;
            if(this.used===this.block.length){
                const full=this.block;
                this.port.postMessage(full,[full.buffer]);
                this.block=new Float32Array(2048);this.used=0;
            }
        }
        return true;
    }
}
registerProcessor("qv-capture-tap",QvCaptureTap);
