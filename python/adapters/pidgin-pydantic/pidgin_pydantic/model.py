from __future__ import annotations

from typing import TYPE_CHECKING, Self

from pydantic import BaseModel, ConfigDict, Field

from .parser import parse_pgn, to_pgn

if TYPE_CHECKING:
    from pidgin_runtime import Verdict


PgnFieldValue = bool | str | int | float | list[str] | None


class PgnPacket(BaseModel):
    model_config = ConfigDict(extra="forbid")

    run_id: str = ""
    directive: str = "run"
    fields: dict[str, PgnFieldValue] = Field(default_factory=dict)

    def validate_with_core(self, host: str = ".") -> Verdict:
        """Delegate authoritative validation and safety checking to `pidgin_runtime.Pidgin`."""
        from pidgin_runtime import Pidgin

        return Pidgin(host=host).check(self.to_pgn())

    @classmethod
    def from_pgn(cls, text: str) -> Self:
        parsed = parse_pgn(text)
        fields: dict[str, PgnFieldValue] = {}
        for k, v in parsed["fields"].items():
            if isinstance(v, str) and v.lower() in ("yes", "no"):
                fields[k] = v.lower() == "yes"
            else:
                fields[k] = v
        return cls(
            run_id=parsed["header"]["run_id"],
            directive=parsed["header"]["directive"],
            fields=fields,
        )

    def to_pgn(self) -> str:
        out: dict[str, str | list[str] | None] = {}
        for k, v in self.fields.items():
            if isinstance(v, bool):
                out[k] = "yes" if v else "no"
            elif isinstance(v, list):
                out[k] = [str(x) for x in v]
            else:
                out[k] = str(v) if v is not None else None
        return to_pgn(self.run_id, self.directive, out)


class PgnBaseModel(BaseModel):
    @classmethod
    def _cfg(cls, key: str, default: str = "") -> str:
        cfg: object = cls.model_config
        if isinstance(cfg, dict) and key in cfg:
            val: object = cfg[key]
            return str(val) if val is not None else default
        return default

    @classmethod
    def from_pgn(cls, text: str) -> Self:
        parsed = parse_pgn(text)
        kwargs: dict[str, object] = {}
        pgn_to_model: dict[str, str] = {}
        for field_name, field_info in cls.model_fields.items():
            extra_raw = field_info.json_schema_extra
            extra: dict[str, object] = extra_raw if isinstance(extra_raw, dict) else {}
            pgn_key = extra.get("pgn_field", field_name)
            pgn_to_model[str(pgn_key)] = field_name
        for pgn_key, raw_value in parsed["fields"].items():
            model_key = pgn_to_model.get(pgn_key)
            if model_key and model_key in cls.model_fields:
                parsed_val: object = raw_value
                if isinstance(raw_value, str) and raw_value.lower() in ("yes", "no"):
                    parsed_val = raw_value.lower() == "yes"
                kwargs[model_key] = parsed_val
        run_id = parsed["header"]["run_id"] or cls._cfg("pgn_run_id")
        if run_id:
            kwargs.setdefault("run_id", run_id)
        return cls(**kwargs)

    def to_pgn(self) -> str:
        model_fields = type(self).model_fields
        fields: dict[str, str | list[str] | None] = {}
        for field_name, field_info in model_fields.items():
            value: object = getattr(self, field_name, None)
            if value is None:
                continue
            extra_raw = field_info.json_schema_extra
            extra: dict[str, object] = extra_raw if isinstance(extra_raw, dict) else {}
            pgn_key = str(extra.get("pgn_field", field_name))
            if isinstance(value, bool):
                fields[pgn_key] = "yes" if value else "no"
            elif isinstance(value, list):
                fields[pgn_key] = [str(v) for v in value]
            else:
                fields[pgn_key] = str(value)
        run_id = self._cfg("pgn_run_id") or str(getattr(self, "run_id", "") or "run.0")
        directive = self._cfg("pgn_directive", "run")
        return to_pgn(run_id, directive, fields)
