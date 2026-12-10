//! Exercise the old extension's sync handshake in an isolated test process.
//! No HTTP requests, browser tabs, ERP rows, or user files are involved.
#[path = "../src/sync.rs"]
mod sync;
use serde_json::json;
use std::{sync::mpsc, thread, time::{Duration, Instant}};

#[test]
fn existing_extension_sync_and_apply_handshake() {
    assert_eq!(sync::get_pending_apply()["needsSync"],true);
    let seq=sync::set_state(json!({"code":"TEST-ONLY","canAutoFill":true,"gridRows":[]}));
    assert_eq!(sync::get_state(seq-1)["state"]["code"],"TEST-ONLY");
    assert_eq!(sync::get_state(seq)["changed"],false);
    assert_eq!(sync::get_pending_apply()["needsSync"],false);
    assert_eq!(sync::get_state(seq+1000)["state"]["code"],"TEST-ONLY", "A monitor retaining the pre-restart sequence must receive the fresh state");
    let (tx,rx)=mpsc::channel();
    let worker=thread::spawn(move||tx.send(sync::submit_apply(json!([]))).unwrap());
    let start=Instant::now();
    let pending=loop {let value=sync::get_pending_apply();if value["hasPending"]==true {break value;}assert!(start.elapsed()<Duration::from_secs(3));thread::sleep(Duration::from_millis(5));};
    assert_eq!(pending["updates"],json!([]));
    sync::complete_apply("wrong-request-id",json!({"ok":false}));
    assert!(rx.try_recv().is_err());
    let id=pending["reqId"].as_str().unwrap();
    sync::complete_apply(id,json!({"ok":true,"reqId":id,"updated":0}));
    let result=rx.recv_timeout(Duration::from_secs(3)).unwrap();assert_eq!(result["ok"],true);assert_eq!(result["updated"],0);
    worker.join().unwrap();assert_eq!(sync::get_pending_apply()["hasPending"],false);

    let seq=sync::m1a_set_state(json!({"sample":"TEST-ONLY"}));
    assert_eq!(sync::m1a_get_state(seq-1)["state"]["sample"],"TEST-ONLY");
    assert_eq!(sync::m1a_get_state(seq)["changed"],false);
    assert_eq!(sync::m1a_get_state(seq+1000)["state"]["sample"],"TEST-ONLY");
    let command_seq=sync::m1a_push_command(json!({"action":"test-only"}));
    let command=sync::m1a_take_command();assert_eq!(command["command"]["cmdSeq"],command_seq);assert_eq!(command["command"]["action"],"test-only");
    assert_eq!(sync::m1a_take_command()["hasCommand"],false);
}
