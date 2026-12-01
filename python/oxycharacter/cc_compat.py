"""Documented Character Creator Python calls backed by OxyCharacter's SDK."""

import runpy
import sys
from enum import Enum, IntFlag
from importlib.util import module_from_spec, spec_from_file_location
from pathlib import Path
from types import ModuleType

from . import attach


class _ObjectType(IntFlag):
    OBJECT = 1
    AVATAR = 2


class _AvatarType(Enum):
    ALL = "all"
    STANDARD = "standard"
    STANDARD_SERIES = "standard-series"
    NON_STANDARD = "non-standard"
    NON_HUMAN = "non-human"


class _Compatible:
    def __getattr__(self, name):
        if name.startswith("__"):
            raise AttributeError(name)
        raise AttributeError(f"RLPy.{type(self).__name__}.{name} is unavailable in OxyCharacter")


class RINode(_Compatible):
    def __init__(self, name, node_id):
        self._name = name
        self._id = node_id
        self._parent = None
        self._children = []

    def GetName(self):
        return self._name

    def GetID(self):
        return self._id

    def GetParent(self):
        return self._parent

    def GetChildren(self):
        return self._children.copy() or None


class RISkeletonComponent(_Compatible):
    def __init__(self, joints):
        self._nodes = {
            bone["name"]: RINode(bone["name"], index)
            for index, bone in enumerate(joints)
        }
        for bone in joints:
            node = self._nodes[bone["name"]]
            if bone["parent"] is not None:
                node._parent = self._nodes[bone["parent"]]
                node._parent._children.append(node)

    def GetRootBone(self):
        return next((node for node in self._nodes.values() if node.GetParent() is None), None)

    def GetMotionBones(self):
        return list(self._nodes.values())

    def GetSkinBones(self):
        return self.GetMotionBones()


class RIAvatar(_Compatible):
    def __init__(self, app):
        self._app = app
        self._skeleton = None

    def GetName(self):
        return self._app.info["base"]["name"]

    def GetType(self):
        return _ObjectType.AVATAR

    def IsSelected(self):
        return True

    def GetSkeletonComponent(self):
        if self._skeleton is None and self._app.info["base"]["bones"] > 0:
            self._skeleton = RISkeletonComponent(list(self._app.joints().values()))
        return self._skeleton


class RScene(_Compatible):
    def __init__(self, app):
        self._avatar = RIAvatar(app)

    def GetAvatars(self, eAvatarType=_AvatarType.ALL):
        if eAvatarType in (_AvatarType.ALL, _AvatarType.NON_STANDARD):
            return [self._avatar]
        return []

    def GetSelectedObjects(self):
        return [self._avatar]

    def FindObjects(self, eType, strName=None):
        if eType & (_ObjectType.AVATAR | _ObjectType.OBJECT):
            if strName is None or strName == self._avatar.GetName():
                return [self._avatar]
        return []

    def FindObject(self, eType, strName):
        return next(iter(self.FindObjects(eType, strName)), None)


def _unsupported(name):
    if name.startswith("__"):
        raise AttributeError(name)
    raise AttributeError(f"RLPy.{name} is unavailable in OxyCharacter")


def _module(app):
    module = ModuleType("RLPy")
    module.__getattr__ = _unsupported
    module.RScene = RScene(app)
    module.RIAvatar = RIAvatar
    module.RINode = RINode
    module.RISkeletonComponent = RISkeletonComponent
    module.EObjectType_Object = _ObjectType.OBJECT
    module.EObjectType_Avatar = _ObjectType.AVATAR
    for suffix, value in (
        ("All", _AvatarType.ALL),
        ("Standard", _AvatarType.STANDARD),
        ("StandardSeries", _AvatarType.STANDARD_SERIES),
        ("NonStandard", _AvatarType.NON_STANDARD),
        ("NonHuman", _AvatarType.NON_HUMAN),
    ):
        setattr(module, f"EAvatarType_{suffix}", value)
    return module


def _run():
    mode, path, *args = sys.argv[1:]
    entry = Path(path)
    app = attach()  # Redirects script output to the existing plugin log.
    sys.modules["RLPy"] = _module(app)
    sys.argv[:] = [str(entry), *args]
    sys.path.insert(0, str(entry.parent))
    if mode == "folder":
        spec = spec_from_file_location(
            "_oxy_cc_plugin", entry, submodule_search_locations=[str(entry.parent)]
        )
        plugin = module_from_spec(spec)
        sys.modules[spec.name] = plugin
        spec.loader.exec_module(plugin)
        info = getattr(plugin, "rl_plugin_info", {})
        if isinstance(info, dict) and info.get("ap", "Any") not in ("Any", "Character Creator"):
            raise RuntimeError("This plugin declares a different host application")
        initialize = getattr(plugin, "initialize_plugin", None)
        if not callable(initialize):
            raise RuntimeError("Plugin main.py needs an initialize_plugin() function")
        initialize()
    else:
        runpy.run_path(str(entry), run_name="__main__")


if __name__ == "__main__":
    _run()
