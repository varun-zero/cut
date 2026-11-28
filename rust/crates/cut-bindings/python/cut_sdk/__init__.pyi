from typing import Dict, Optional

def bundle(
    entry_path: str,
    virtual_files: Optional[Dict[str, str]] = None,
) -> str: ...

def get_compositions(
    bundle_id: str,
    input_props_json: Optional[str] = None,
) -> str: ...

def select_composition(
    bundle_id: str,
    composition_id: Optional[str] = None,
    input_props_json: Optional[str] = None,
) -> str: ...

def render_still(
    bundle_id: str,
    output_path: str,
    composition_id: Optional[str] = None,
    input_props_json: Optional[str] = None,
    frame: int = 0,
    image_format: Optional[str] = None,
    scale: Optional[float] = None,
) -> str: ...

def render_media(
    bundle_id: str,
    output_path: str,
    composition_id: Optional[str] = None,
    input_props_json: Optional[str] = None,
    codec: Optional[str] = None,
    muted: bool = False,
    options_json: Optional[str] = None,
) -> str: ...

def plan_distributed_render(request_json: str) -> str: ...

def drop_bundle(bundle_id: str) -> bool: ...
